//! Starting a chat in a project: beside the one in use, or on a harness and
//! account the phone chose.

use std::path::Path;

use gpui_kit::{
    App, Context, Entity, Window,
    base::Placement,
    component::dock::{DockPlacement, NodeId, PaneRef, PanelId},
};
use vortex_agent::{Effort, PermissionMode};
use vortex_chat::{ChatEvent, ChatView, SignIn};

use super::{Workspace, chats::Place};
use crate::{chat_panel::ChatPanel, project::Project, remote};

/// What a new chat starts with.
pub(super) struct Start<'a> {
    pub(super) place: Place,
    pub(super) agent: &'a str,
    /// `None` leaves it to the harness's accounts.
    pub(super) sign_in: Option<SignIn>,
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
    pub(super) fn of(chat: &ChatView) -> Self {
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
        // A new tab goes on in the mode and effort the user last worked in,
        // and on that harness.
        let active = (self.active_chat.as_ref()).map(|active| active.read(cx).chat().read(cx));
        let choices = active.map_or_default(Choices::of);
        let agent = active.map_or("", ChatView::agent_name).to_owned();
        let start = Start {
            place,
            agent: &agent,
            sign_in: self.next_sign_in(project.read(cx).root(), &agent, cx),
            choices,
        };
        self.add_chat_as(&start, project, window, cx)
    }

    /// The sign-in a new chat in `folder` starts with on harness `agent`:
    /// the one in use there, else the one last used there, else the one the
    /// user works with elsewhere.
    pub(crate) fn next_sign_in(&self, folder: &Path, agent: &str, cx: &App) -> Option<SignIn> {
        let active = self.active_chat.as_ref().map(|active| active.read(cx));
        let used = active.map(|panel| panel.chat().read(cx).sign_in());
        if active.is_some_and(|panel| panel.project().read(cx).root() == folder) {
            return used;
        }
        let agent = self.backends.get(agent).name();
        let last = self.project_accounts.of(folder).remove(agent);
        last.filter(|last| last.is_there(self.accounts.read(cx)))
            .or(used)
    }

    /// Notes which account `panel`'s project is worked on with, as `event`
    /// says that it is.
    pub(super) fn note_account(&mut self, event: &ChatEvent, panel: &Entity<ChatPanel>, cx: &App) {
        if !matches!(event, ChatEvent::TurnStarted | ChatEvent::AccountChanged) {
            return;
        }
        let panel = panel.read(cx);
        let chat = panel.chat().read(cx);
        let folder = panel.project().read(cx).root();
        let noted = self
            .project_accounts
            .used(folder, chat.agent_name(), chat.sign_in());
        if let Err(error) = noted {
            log::warn!("cannot keep the project's account: {error:#}");
        }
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
            sign_in,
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
            if let Some(sign_in) = sign_in {
                chat.start_signed_in(sign_in, cx);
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
            sign_in: Some(event.sign_in.clone()),
            choices,
        };
        self.add_chat_as(&start, &project, window, cx);
    }
}
