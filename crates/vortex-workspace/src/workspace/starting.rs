//! Starting a chat in a project: beside the one in use, or on a harness and
//! account the phone chose.

use gpui_kit::{
    App, Context, Entity, Window,
    base::Placement,
    component::dock::{DockPlacement, NodeId, PaneRef, PanelId},
};
use vortex_agent::{Effort, PermissionMode};
use vortex_chat::ChatView;

use super::{Workspace, chats::Place};
use crate::{chat_panel::ChatPanel, project::Project, remote};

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
        panel: &Entity<ChatPanel>,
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
        self.place(&panel, place, window, cx);
        self.activate(Some(panel), window, cx);
        self.sync_running(cx);
        chat
    }

    /// Puts a new chat's `panel` where `place` says of the focused group.
    fn place(
        &mut self,
        panel: &Entity<ChatPanel>,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let beside = self.focused_group(cx);
        let placement = match place {
            Place::Tab => None,
            Place::Right => Some(Placement::Right),
            Place::Below => Some(Placement::Bottom),
        };
        if let Some((node, placement)) = beside.zip(placement) {
            self.dock_split(panel, (node, placement), window, cx);
            return;
        }
        let own = panel.read(cx).project().clone();
        let tab = beside.map(|node| (node, self.after_project(node, &own, cx)));
        self.dock_tab(panel, tab, window, cx);
    }

    /// Where the tabs of `project` end in the group `node`, so that a new
    /// one stands by them; `None` without any, for the group's end.
    fn after_project(&self, node: NodeId, project: &Entity<Project>, cx: &App) -> Option<usize> {
        let dock = self.dock.read(cx);
        let tree = dock.layout(DockPlacement::Center)?;
        let PaneRef::Tabs { panels, .. } = tree.find_node(node)?.kind() else {
            return None;
        };
        let of_project = |id: &PanelId| {
            let panel = self.chat_in(*id);
            panel.is_some_and(|panel| panel.read(cx).project() == project)
        };
        panels.iter().rposition(of_project).map(|last| last + 1)
    }

    /// Starts the session the phone asked for: in the project of a chat, as
    /// that one is set, or in a folder.
    pub(super) fn start_phone_chat(
        &mut self,
        event: &remote::StartSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (project, choices) = match &event.from {
            remote::Origin::Folder(folder) => {
                (self.project_at(folder, window, cx), Choices::default())
            }
            remote::Origin::Chat(id) => {
                let mut tabs = self.chats.iter();
                let Some(tab) = tabs.find(|tab| tab.panel.entity_id() == *id) else {
                    return;
                };
                let panel = tab.panel.read(cx);
                let from = panel.chat().read(cx);
                let mut choices = Choices::of(from);
                if from.agent_name() != event.harness {
                    // Each harness has efforts of its own.
                    choices.effort = None;
                }
                (panel.project().clone(), choices)
            }
        };
        let start = Start {
            place: Place::Tab,
            agent: &event.harness,
            account: event.account.clone(),
            choices,
        };
        self.add_chat_as(&start, &project, window, cx);
    }
}
