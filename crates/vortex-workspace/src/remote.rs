//! The phone's side of Vortex: one connection for the whole application,
//! to the relay the user chose in the setup dialog, carrying the open chats of every window.
//! The chats it shows and answers are the ones the windows register.

mod control;
mod deploy;
mod git_meter;
mod invitation;
mod messages;
mod sessions;
mod status;
mod theme;
mod wake;

pub use invitation::{End, InviteView, Phase};
use status::Link;
pub use status::Status;

use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, EntityId, EventEmitter, Global,
    Subscription, Task, WeakEntity, Window,
};
use vortex_remote::{Event, Harness, HarnessAccounts, Pairing, Remote, Saved, Sent, Session};

use vortex_chat::ChatView;

use crate::chat_panel::ChatPanel;

/// Changes reach the phone at most this often, so streaming text does not
/// outrun the relay's limits.
const FLUSH: Duration = Duration::from_millis(250);
const STATE_FILE: &str = "remote.json";

/// What the phone was last told that does not belong to one session.
type Told = (Vec<Session>, Vec<Harness>, Vec<HarnessAccounts>);

struct Tracked {
    panel: WeakEntity<ChatPanel>,
    window: AnyWindowHandle,
    /// What the phone has of this chat's transcript.
    sent: Sent,
    /// The permission request the phone was last told of.
    asked: Option<String>,
    /// What the phone was last told the session is set to, and its meters.
    controls: Option<(vortex_remote::Controls, Vec<vortex_remote::Meter>)>,
    /// What was last seen of the chat, for waking a phone that is not there.
    seen: wake::Seen,
    /// When the chat last did something a person would call activity, as a
    /// tick of the hub's clock: a row, a request, a turn starting or ending.
    /// The phone lists the most recently active first, as the desktop does.
    active: u64,
    /// What `active` was last judged from.
    shape: (usize, bool, bool),
    _watch: Subscription,
    /// A new reading of the project's repository changes what the phone is told.
    _repo_watch: Subscription,
    /// A new reading of the chat's processes, when the app reads any.
    _process_watch: Option<Subscription>,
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
    /// Whether a phone is on the relay. Each frame sent while none is is a
    /// request the shared relay bills for and reads for nobody.
    phone: bool,
    /// The relay did not answer since the connection started.
    retrying: bool,
    chats: Vec<Tracked>,
    watching: Option<EntityId>,
    /// The sessions, harnesses and accounts the phone was last told of.
    told: Option<Told>,
    /// Counts the moments of activity, so chats can be put in order of it.
    clock: u64,
    /// Files the phone is sending with its next message.
    uploads: vortex_remote::uploads::Uploads,
    flushing: Option<Task<()>>,
    /// The invitation being used to pair a phone, and the pairing made for one allowed.
    invitations: invitation::Invitations,
    /// Watching for a deploy of the relay to finish, and the window that
    /// asked for it.
    deploying: Option<(Task<()>, AnyWindowHandle)>,
}

/// The deploy the user started finished and its relay was taken.
pub use control::StartSession;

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
        let id = panel.entity_id();
        let watch = cx.observe(&chat, move |this, chat, cx| {
            this.wake_for(id, chat.read(cx));
            this.changed(cx);
        });
        let repo = panel.read(cx).project().read(cx).repo().clone();
        let repo_watch = cx.observe(&repo, |this, _, cx| this.changed(cx));
        let process_watch = chat
            .read(cx)
            .process_meter()
            .cloned()
            .map(|meter| cx.observe(&meter, |this, _, cx| this.changed(cx)));
        let seen = wake::Seen::of(
            chat.read(cx).remote_ask().map(|ask| ask.request),
            chat.read(cx).remote_running(),
        );
        self.clock += 1;
        let active = self.clock;
        let shape = (
            chat.read(cx).remote_len(),
            chat.read(cx).remote_asking(),
            chat.read(cx).remote_running(),
        );
        self.chats.push(Tracked {
            panel: panel.downgrade(),
            window: window.window_handle(),
            sent: Sent::default(),
            asked: None,
            controls: None,
            seen,
            active,
            shape,
            _watch: watch,
            _repo_watch: repo_watch,
            _process_watch: process_watch,
        });
        self.changed(cx);
    }

    /// Tells the relay when `chat` has something a sleeping phone should hear
    /// of. This does not wait for a phone to be there: that is the point.
    fn wake_for(&mut self, id: EntityId, chat: &ChatView) {
        let Some(tracked) = self.chats.iter_mut().find(|t| t.panel.entity_id() == id) else {
            return;
        };
        let shape = (
            chat.remote_len(),
            chat.remote_asking(),
            chat.remote_running(),
        );
        if shape != tracked.shape {
            tracked.shape = shape;
            self.clock += 1;
            tracked.active = self.clock;
        }
        let ask = chat.remote_ask().map(|ask| ask.request);
        let wake = tracked.seen.change(ask, chat.remote_running());
        if let (Some(wake), Some(connection), true) = (wake, &self.remote, self.online) {
            connection.remote.wake(wake);
        }
    }

    pub fn forget_chat(&mut self, id: EntityId, cx: &mut Context<Self>) {
        self.chats.retain(|chat| chat.panel.entity_id() != id);
        self.changed(cx);
    }

    #[must_use]
    pub fn status(&self) -> Status {
        let link = match (
            &self.saved.pairing,
            &self.remote,
            self.online,
            self.retrying,
        ) {
            (None, ..) => Link::Unpaired,
            (Some(_), None, ..) => Link::NotStarted,
            (Some(_), Some(_), true, _) if self.phone => Link::Phone,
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
        self.settle_invitations();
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
                self.phone = false;
                self.retrying = true;
            }
            // A second Vortex took the room's place; this one comes back by itself, as it does after any drop.
            Event::Replaced => {}
            Event::PhoneLeft => {
                log::info!("remote: the relay says the phone has gone");
                self.phone = false;
                self.watching = None;
                self.uploads.clear();
            }
            Event::PhoneJoined => {
                log::info!("remote: the relay says a phone joined; greeting it");
                self.phone = true;
                self.greet(cx);
                self.told = None;
                for chat in &mut self.chats {
                    chat.sent.reset();
                    chat.asked = None;
                    chat.controls = None;
                }
                self.changed(cx);
            }
            Event::Message(message) => self.on_message(message, cx),
        }
        cx.notify();
    }

    /// Something a phone may show changed; tells it soon.
    fn changed(&mut self, cx: &mut Context<Self>) {
        if self.remote.is_none() || !self.phone || self.flushing.is_some() {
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
