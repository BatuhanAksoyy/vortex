//! Starting a chat in a project: beside the one in use, or on a harness and
//! account the phone chose.

use gpui_kit::{
    Context, Entity, Window,
    component::dock::{DockPlacement, InsertTarget, PanelId, panel_handle},
};
use vortex_agent::{Effort, PermissionMode};
use vortex_chat::ChatView;

use super::{Workspace, chats::Place};
use crate::{project::Project, remote};

/// What a new chat starts with.
pub(super) struct Start<'a> {
    pub(super) place: Place,
    pub(super) agent: &'a str,
    pub(super) account: Option<String>,
    pub(super) choices: Choices,
}

/// The permission mode and effort the user last worked with in another
/// chat, for a new one to go on in.
#[derive(Clone, Copy, Default)]
pub(super) struct Choices {
    /// The mode after a plan, then the one in use.
    modes: [Option<PermissionMode>; 2],
    effort: Option<Effort>,
}

impl Choices {
    fn of(chat: &ChatView) -> Self {
        Self {
            modes: [chat.mode_after_plan(), chat.known_mode()],
            effort: chat.chosen_effort(),
        }
    }
}

impl Workspace {
    pub(super) fn add_beside(
        &mut self,
        panel: &Entity<crate::chat_panel::ChatPanel>,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ChatView> {
        let project = panel.read(cx).project().clone();
        let chat = self.add_chat(place, &project, window, cx);
        if matches!(place, Place::Tab) {
            let previous = panel.read(cx).chat().clone();
            chat.update(cx, |chat, cx| chat.defer_session(previous.read(cx)));
        }
        chat
    }

    /// Starts a chat in `project` beside the focused one.
    pub(super) fn add_chat(
        &mut self,
        place: Place,
        project: &Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ChatView> {
        // A new tab goes on in the mode and effort the user last worked in.
        let active = (self.active_chat.as_ref()).map(|active| active.read(cx).chat().read(cx));
        let choices = active.map_or_default(Choices::of);
        // And with the harness and account the user last worked with.
        let agent = active.map_or("", ChatView::agent_name).to_owned();
        let account = active.and_then(ChatView::account).map(str::to_owned);
        let start = Start {
            place,
            agent: &agent,
            account,
            choices,
        };
        self.add_chat_as(&start, project, window, cx)
    }

    /// Starts a chat in `project` on `agent` and `account`, with `choices`.
    pub(super) fn add_chat_as(
        &mut self,
        start: &Start,
        project: &Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ChatView> {
        let Start {
            place,
            agent,
            account,
            choices,
        } = start;
        let place = *place;
        let panel = self.new_chat_panel(project, agent, window, cx);
        let chat = panel.read(cx).chat().clone();
        chat.update(cx, |chat, cx| {
            for mode in choices.modes.into_iter().flatten() {
                chat.start_in_mode(mode, cx);
            }
            if let Some(effort) = choices.effort {
                chat.start_with_effort(effort, cx);
            }
            if let Some(account) = &account {
                chat.start_with_account(account, cx);
            }
        });
        let beside = self.focused_group(cx);
        let id = PanelId::from(panel.entity_id());
        self.dock.update(cx, |dock, cx| {
            dock.add_panel_view(
                panel_handle(panel.clone()),
                DockPlacement::Center,
                None,
                window,
                cx,
            );
            let Some(node) = beside else {
                return;
            };
            // Moved, not `split_at`, which adds the panel beside `node` but
            // leaves it in the group it was added to as well.
            let target = match place {
                Place::Tab => InsertTarget::Tabs {
                    node,
                    ix: None,
                    activate: true,
                },
                Place::Right => InsertTarget::Split {
                    node,
                    placement: gpui_kit::base::Placement::Right,
                    size: None,
                },
            };
            dock.move_panel(id, target, window, cx);
        });
        self.activate(Some(panel), window, cx);
        self.sync_running(cx);
        chat
    }

    /// Starts the session the phone asked for, in the project of the one it
    /// named, on the harness and account that session offers.
    pub(super) fn start_phone_chat(
        &mut self,
        event: &remote::StartSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self
            .chats
            .iter()
            .find(|tab| tab.panel.entity_id() == event.from)
            .map(|tab| tab.panel.clone())
        else {
            return;
        };
        let project = panel.read(cx).project().clone();
        let from = panel.read(cx).chat().read(cx);
        let mut choices = Choices::of(from);
        if from.agent_name() != event.harness {
            // Each harness has efforts of its own.
            choices.effort = None;
        }
        let start = Start {
            place: Place::Tab,
            agent: &event.harness,
            account: event.account.clone(),
            choices,
        };
        self.add_chat_as(&start, &project, window, cx);
    }
}
