//! The phone's side of Vortex: one connection for the whole application,
//! to the relay the user chose in the setup dialog, carrying the open chats of every window.
//! The chats it shows and answers are the ones the windows register.

mod deploy;
mod sessions;
mod status;
mod theme;

use status::Link;
pub use status::Status;

use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, EntityId, EventEmitter, Global,
    Subscription, Task, WeakEntity, Window,
};
use vortex_remote::{Event, FromPhone, Pairing, Remote, Saved, Sent, Session, ToPhone};

use crate::chat_panel::ChatPanel;

/// Changes reach the phone at most this often, so streaming text does not
/// outrun the relay's limits.
const FLUSH: Duration = Duration::from_millis(250);
const STATE_FILE: &str = "remote.json";

struct Tracked {
    panel: WeakEntity<ChatPanel>,
    window: AnyWindowHandle,
    /// What the phone has of this chat's transcript.
    sent: Sent,
    /// The permission request the phone was last told of.
    asked: Option<String>,
    _watch: Subscription,
}

/// The relay connection, and the task that hears from it.
struct Connection {
    remote: Remote,
    relay: String,
    _events: Task<()>,
}

#[derive(Default)]
pub struct Hub {
    data_dir: Option<PathBuf>,
    /// What the user chose in the dialog; settings files do not reach it.
    saved: Saved,
    remote: Option<Connection>,
    online: bool,
    /// The relay did not answer since the connection started.
    retrying: bool,
    chats: Vec<Tracked>,
    watching: Option<EntityId>,
    told: Vec<Session>,
    flushing: Option<Task<()>>,
    /// Watching for a deploy of the relay to finish, and the window that
    /// asked for it.
    deploying: Option<(Task<()>, AnyWindowHandle)>,
}

/// The deploy the user started finished and its relay was taken.
pub struct Deployed {
    pub window: AnyWindowHandle,
}

impl EventEmitter<Deployed> for Hub {}

struct HubHandle(Entity<Hub>);

impl Global for HubHandle {}

pub fn init(cx: &mut App) {
    let hub = cx.new(|_| Hub::default());
    cx.set_global(HubHandle(hub));
}

#[must_use]
pub fn hub(cx: &App) -> Entity<Hub> {
    cx.global::<HubHandle>().0.clone()
}

impl Hub {
    /// Where the state is kept; the first window to know it loads it.
    pub fn use_data_dir(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        if self.data_dir.is_some() {
            return;
        }
        self.saved = Saved::load(&dir.join(STATE_FILE));
        self.data_dir = Some(dir);
        self.sync(cx);
    }

    /// A chat of a window, to be listed to the phone.
    pub fn register(&mut self, panel: &Entity<ChatPanel>, window: &Window, cx: &mut Context<Self>) {
        let chat = panel.read(cx).chat().clone();
        let watch = cx.observe(&chat, |this, _, cx| this.changed(cx));
        self.chats.push(Tracked {
            panel: panel.downgrade(),
            window: window.window_handle(),
            sent: Sent::default(),
            asked: None,
            _watch: watch,
        });
        self.changed(cx);
    }

    pub fn forget_chat(&mut self, id: EntityId, cx: &mut Context<Self>) {
        self.chats.retain(|chat| chat.panel.entity_id() != id);
        self.changed(cx);
    }

    pub fn status(&self) -> Status {
        let link = match (
            &self.saved.pairing,
            &self.remote,
            self.online,
            self.retrying,
        ) {
            (None, ..) => Link::Unpaired,
            (Some(_), None, ..) => Link::NotStarted,
            (Some(_), Some(_), true, _) => Link::Online,
            (Some(_), Some(_), false, true) => Link::Retrying,
            (Some(_), Some(_), false, false) => Link::Connecting,
        };
        Status::of(self.saved.enabled, !self.saved.in_use().is_empty(), link)
    }

    /// The relay address kept, or empty.
    #[must_use]
    pub fn relay(&self) -> &str {
        self.saved.in_use()
    }

    /// Whether the relay in use is the default one, with one to use.
    #[must_use]
    pub fn uses_default(&self) -> bool {
        self.saved.relay.is_empty() && !vortex_remote::DEFAULT_RELAY.is_empty()
    }

    /// Goes back to the default relay.
    pub fn use_default(&mut self, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.change(
            |saved| {
                saved.use_default();
                Ok(())
            },
            cx,
        )
    }

    #[must_use]
    pub fn enabled(&self) -> bool {
        self.saved.enabled
    }

    /// Whether a deploy is under way.
    #[must_use]
    pub fn deploying(&self) -> bool {
        self.deploying.is_some()
    }

    /// The link the QR code carries, while a phone is paired.
    #[must_use]
    pub fn link(&self) -> Option<String> {
        self.saved.link()
    }

    /// Applies `edit` to what is kept, writes it, and then connects or
    /// disconnects to match; nothing changes if either fails.
    pub(super) fn change(
        &mut self,
        edit: impl FnOnce(&mut Saved) -> anyhow::Result<()>,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let dir = self
            .data_dir
            .clone()
            .ok_or_else(|| anyhow::anyhow!("no data folder"))?;
        let mut saved = self.saved.clone();
        edit(&mut saved)?;
        saved.save(&dir.join(STATE_FILE))?;
        self.saved = saved;
        self.remote = None;
        self.sync(cx);
        Ok(())
    }

    /// Takes `text` as the relay. A phone paired through another relay is
    /// unpaired.
    pub fn set_relay(&mut self, text: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.change(|saved| saved.set_relay(text), cx)
    }

    pub fn set_enabled(&mut self, on: bool, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.change(
            |saved| {
                saved.enabled = on;
                Ok(())
            },
            cx,
        )
    }

    /// Pairs a new phone, which unpairs the one before.
    pub fn pair(&mut self, cx: &mut Context<Self>) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.saved.in_use().is_empty(),
            "set the relay address first"
        );
        self.change(
            |saved| {
                saved.pairing = Some(Pairing::generate()?);
                Ok(())
            },
            cx,
        )
    }

    /// Forgets the phone: it cannot rejoin, and Vortex leaves the room.
    pub fn unpair(&mut self, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.change(
            |saved| {
                saved.pairing = None;
                Ok(())
            },
            cx,
        )
    }

    /// Connects, or disconnects, to match what is kept.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let wanted = (self.saved.enabled && !self.saved.in_use().is_empty())
            .then(|| self.saved.in_use().to_owned());
        let running = self.remote.as_ref().map(|it| it.relay.as_str());
        if wanted.is_some() && running == wanted.as_deref() {
            return;
        }
        self.remote = None;
        self.online = false;
        self.retrying = false;
        if let (Some(relay), Some(pairing)) = (wanted, self.saved.pairing.clone()) {
            self.connect(&pairing, relay, cx);
        }
        cx.notify();
    }

    fn connect(&mut self, pairing: &Pairing, relay: String, cx: &mut Context<Self>) {
        match Remote::start(pairing, &relay) {
            Ok((remote, events)) => {
                let task = cx.spawn(async move |this, cx| Self::listen(&events, &this, cx).await);
                self.remote = Some(Connection {
                    remote,
                    relay,
                    _events: task,
                });
            }
            Err(error) => log::warn!("remote control did not start: {error:#}"),
        }
    }

    /// Applies what the relay reports, until Vortex stops listening.
    async fn listen(
        events: &async_channel::Receiver<Event>,
        this: &WeakEntity<Self>,
        cx: &mut gpui_kit::AsyncApp,
    ) {
        while let Ok(event) = events.recv().await {
            if this
                .update(cx, |this, cx| this.on_event(event, cx))
                .is_err()
            {
                return;
            }
        }
    }

    fn on_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Connected => {
                self.online = true;
                self.retrying = false;
            }
            Event::Disconnected => {
                self.online = false;
                self.retrying = true;
            }
            Event::PhoneJoined => {
                self.greet(cx);
                self.told.clear();
                for chat in &mut self.chats {
                    chat.sent.reset();
                    chat.asked = None;
                }
                self.changed(cx);
            }
            Event::Message(message) => self.on_message(message, cx),
        }
        cx.notify();
    }

    fn on_message(&mut self, message: FromPhone, cx: &mut Context<Self>) {
        match message {
            FromPhone::Watch { session } => {
                self.watching = self.find(&session).map(|chat| chat.panel.entity_id());
                if let Some(chat) = self
                    .chats
                    .iter_mut()
                    .find(|c| Some(c.panel.entity_id()) == self.watching)
                {
                    chat.sent.reset();
                    chat.asked = None;
                }
                self.changed(cx);
            }
            FromPhone::Send { session, text } => self.send_text(&session, &text, cx),
            FromPhone::Answer {
                session,
                request,
                allow,
            } => self.answer(&session, &request, allow, cx),
        }
    }

    /// Tells a phone that came which protocol Vortex speaks and how it looks.
    fn greet(&self, cx: &App) {
        let Some(connection) = &self.remote else {
            return;
        };
        connection.remote.send(ToPhone::Hello {
            protocol: vortex_remote::PROTOCOL,
            vortex: vortex_remote::deploy::VERSION.to_owned(),
        });
        connection.remote.send(theme::current(cx));
    }

    /// Tells the phone the theme again, as the user changed it.
    pub fn theme_changed(&self, cx: &App) {
        let connection = self.remote.as_ref().filter(|_| self.online);
        if let Some(connection) = connection {
            connection.remote.send(theme::current(cx));
        }
    }

    fn send_text(&mut self, session: &str, text: &str, cx: &mut Context<Self>) {
        let Some((chat, window)) = self.chat_of(session, cx) else {
            return;
        };
        let text = text.to_owned();
        let _ = window.update(cx, |_, window, cx| {
            chat.update(cx, |chat, cx| chat.remote_send(&text, window, cx));
        });
    }

    fn answer(&mut self, session: &str, request: &str, allow: bool, cx: &mut Context<Self>) {
        let Some((chat, window)) = self.chat_of(session, cx) else {
            return;
        };
        let request = request.to_owned();
        let _ = window.update(cx, |_, window, cx| {
            chat.update(cx, |chat, cx| {
                chat.remote_answer(&request, allow, window, cx);
            });
        });
    }

    /// Something a phone may show changed; tells it soon.
    fn changed(&mut self, cx: &mut Context<Self>) {
        if self.remote.is_none() || self.flushing.is_some() {
            return;
        }
        self.flushing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLUSH).await;
            let _ = this.update(cx, |this, cx| {
                this.flushing = None;
                this.flush(cx);
            });
        }));
    }
}

#[cfg(test)]
mod tests;
