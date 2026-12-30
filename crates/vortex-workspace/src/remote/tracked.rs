//! A chat as the hub follows it for the phone: what the phone has of it, and
//! what in it is news.

use gpui_kit::{AnyWindowHandle, App, Context, Entity, EntityId, Subscription, WeakEntity, Window};
use vortex_remote::{Ended, Meter, Sent, ToPhone, Wake};

use super::{Hub, control, sessions, wake};
use crate::chat_panel::ChatPanel;

pub(super) struct Tracked {
    pub panel: WeakEntity<ChatPanel>,
    pub window: AnyWindowHandle,
    /// What the phone has of this chat's transcript.
    pub sent: Sent,
    /// The permission request the phone was last told of.
    pub asked: Option<String>,
    /// What the phone was last told of the session; `None` tells it again.
    pub controls: Option<sessions::SessionTold>,
    /// What was last seen of the chat, for waking a phone that is not there.
    seen: wake::Seen,
    /// When the chat last did something a person would call activity, as a
    /// tick of the hub's clock: a row, a request, a turn starting or ending.
    /// The phone lists the most recently active first, as the desktop does.
    pub active: u64,
    /// What `active` was last judged from.
    shape: Shape,
    /// Its last turn ended, and the phone has not shown it since.
    pub unseen: bool,
    /// The session itself, then what else changes what the phone is told:
    /// new readings of the project's repository and of the chat's processes.
    _watch: Vec<Subscription>,
}

/// What a person would call activity in a chat, in what is cheap to read:
/// its rows, whether it waits for the user, whether a turn runs.
type Shape = (usize, bool, bool);

fn shape(panel: &ChatPanel, cx: &App) -> Shape {
    let chat = panel.chat().read(cx);
    (
        chat.remote_len(),
        panel.is_waiting(cx),
        chat.remote_running(),
    )
}

fn asked(panel: &ChatPanel, cx: &App) -> Option<String> {
    panel.phone_ask(cx).map(|(ask, _)| ask.request)
}

impl Hub {
    /// A chat of a window, to be listed to the phone.
    pub fn register(&mut self, panel: &Entity<ChatPanel>, window: &Window, cx: &mut Context<Self>) {
        let mut watch = vec![cx.observe(panel, |this, panel, cx| {
            this.wake_for(&panel, cx);
            this.changed(cx);
        })];
        let repo = panel.read(cx).project().read(cx).repo().clone();
        watch.push(cx.observe(&repo, |this, _, cx| this.changed(cx)));
        let meter = panel.read(cx).chat().read(cx).process_meter().cloned();
        watch.extend(meter.map(|meter| cx.observe(&meter, |this, _, cx| this.changed(cx))));
        let panel_now = panel.read(cx);
        let shape = shape(panel_now, cx);
        let seen = wake::Seen::of(asked(panel_now, cx), shape.2);
        self.clock += 1;
        self.chats.push(Tracked {
            panel: panel.downgrade(),
            window: window.window_handle(),
            sent: Sent::default(),
            asked: None,
            controls: None,
            seen,
            active: self.clock,
            shape,
            unseen: false,
            _watch: watch,
        });
        self.offer = None;
        self.changed(cx);
    }

    /// Tells the user, and the relay for a sleeping phone, when `panel` has
    /// news. This does not wait for a phone to be there: that is the point.
    fn wake_for(&mut self, panel: &Entity<ChatPanel>, cx: &mut Context<Self>) {
        let id = panel.entity_id();
        let watched = self.phone && self.watching == Some(id);
        let Some(tracked) = self.chats.iter_mut().find(|t| t.panel.entity_id() == id) else {
            return;
        };
        let shape = shape(panel.read(cx), cx);
        if shape != tracked.shape {
            tracked.shape = shape;
            self.clock += 1;
            tracked.active = self.clock;
        }
        let asked_before = tracked.seen.asks();
        let wake = tracked.seen.change(asked(panel.read(cx), cx), shape.2);
        let answered = asked_before && !tracked.seen.asks();
        let window = tracked.window;
        tracked.unseen = match wake {
            Some(Wake::Done) => !watched,
            _ => tracked.unseen && !shape.2,
        };
        if let (Some(wake), Some(connection), true) = (wake, &self.remote, self.online) {
            connection.remote.wake(wake);
        }
        crate::chat_news::follow(wake, answered, panel, window, cx);
    }

    pub fn forget_chat(&mut self, id: EntityId, cx: &mut Context<Self>) {
        let is_it = |chat: &mut Tracked| chat.panel.entity_id() == id;
        for closed in self.chats.extract_if(.., is_it) {
            crate::chat_news::take_back(id, closed.window, cx);
        }
        self.offer = None;
        self.changed(cx);
    }
}

/// The figures beside the chat's own: the repository of its project, as
/// the last reading has it, and the terminals its agent opened. They are
/// read where they are kept up, not here, as this runs on every flush.
fn meters_beside(panel: &ChatPanel, cx: &App) -> Vec<Meter> {
    let repo = panel.project().read(cx).repo().read(cx);
    let mut meters = Vec::new();
    meters.extend(repo.status().map(super::git_meter::meter));
    let terminals = panel.terminals().map(|tabs| tabs.read(cx).agent_count(cx));
    if let Some((count, busy)) = terminals.filter(|(count, _)| *count > 0) {
        meters.push(Meter {
            name: "Terminals".to_owned(),
            value: format!("{busy} running of {count}"),
            ..Meter::default()
        });
    }
    meters
}

impl Tracked {
    /// Has everything of the chat told to the phone again.
    pub fn forget_told(&mut self) {
        self.sent.reset();
        self.asked = None;
        self.controls = None;
    }

    /// How the chat stands that does nothing now, for the list.
    pub fn ended(&self, standing: Option<vortex_chat::Standing>) -> Option<Ended> {
        use vortex_chat::Standing;
        match standing {
            Some(Standing::Failed) => Some(Ended::Failed),
            Some(Standing::Limited) => Some(Ended::Limited),
            Some(Standing::SignedOut) => Some(Ended::SignedOut),
            None => self.unseen.then_some(Ended::Done),
        }
    }

    /// What the phone has not been told yet of this chat: a question the
    /// agent asks, and, while it is the one watched, its settings and rows.
    pub fn changes(&mut self, watched: bool, cx: &App) -> Vec<ToPhone> {
        let Some(panel) = self.panel.upgrade() else {
            return Vec::new();
        };
        let panel = panel.read(cx);
        let id = sessions::key(self.panel.entity_id());
        let mut messages = Vec::new();
        let ask = panel.phone_ask(cx);
        if ask.as_ref().map(|(ask, _)| &ask.request) != self.asked.as_ref() {
            self.asked = ask.as_ref().map(|(ask, _)| ask.request.clone());
            messages.extend(ask.map(|(ask, answers)| ToPhone::Permission {
                session: id.clone(),
                request: ask.request,
                title: ask.title,
                detail: ask.detail,
                edit: ask.edit,
                questions: control::questions(ask.questions),
                answers,
            }));
        }
        if !watched {
            return messages;
        }
        let chat = panel.chat().read(cx);
        let mut meters: Vec<Meter> = chat
            .remote_meters(panel.chat().entity_id(), cx)
            .into_iter()
            .map(control::meter)
            .collect();
        meters.extend(meters_beside(panel, cx));
        let now = sessions::SessionTold {
            controls: control::controls(id.clone(), chat.remote_controls(cx)),
            meters,
            commands: control::commands(chat.remote_commands()),
        };
        messages.extend(now.since(self.controls.take().as_ref()));
        self.controls = Some(now);
        messages.extend(self.sent.changes(&id, &sessions::entries_of(chat)));
        messages
    }
}
