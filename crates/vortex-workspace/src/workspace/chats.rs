//! The chats in the dock: where a new chat goes, and which one is worked in.

use std::collections::HashSet;

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, SharedString, Subscription, WeakEntity,
    Window,
    component::dock::{
        DockArea, DockEvent, DockPlacement, DockSkin, NodeId, PaneNode, PaneRef, PanelId,
        PanelStyle,
    },
};
use vortex_chat::{ChatEvent, ChatView, Status};

use super::Workspace;
use crate::{
    chat_panel::{ChatPanel, ChatPanelEvent},
    project::Project,
    remote,
};

pub(super) struct ChatTab {
    pub(super) panel: Entity<ChatPanel>,
    _subscriptions: [Subscription; 3],
}

/// Where a new chat goes, relative to the focused one.
#[derive(Clone, Copy)]
pub enum Place {
    Tab,
    Right,
    Below,
}

pub(super) fn new_dock(window: &mut Window, cx: &mut gpui_kit::App) -> Entity<DockArea> {
    let (area, skin) = DockSkin::dock_area("chats", None, window, cx);
    skin.set_panel_style(PanelStyle::TabBar, cx);
    skin.set_close_button_visible(true, cx);
    area
}

impl Workspace {
    pub(super) fn watch_dock(
        dock: &Entity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(dock, window, |this, _, event, window, cx| {
            if matches!(event, DockEvent::LayoutChanged) {
                this.note_tab_places(cx);
                this.sync_tabs(cx);
                this.follow_dock(window, cx);
                // A split or a closed group changes which chats show.
                this.sync_terminal(window, cx);
                this.save_layout(cx);
            }
        })
    }

    /// A chat in `project`, not yet placed in the dock.
    pub(super) fn new_chat_panel(
        &mut self,
        project: &Entity<Project>,
        agent: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ChatPanel> {
        let (backends, accounts, root) = (
            self.backends.clone(),
            self.accounts.clone(),
            project.read(cx).root().to_owned(),
        );
        let backend = backends.get(agent);
        let sign_ins = self.project_accounts.of(&root);
        let notes = self.data_dir.as_ref().map(|dir| dir.join("notes"));
        let chat = cx.new(|cx| {
            let mut chat = ChatView::new(backend, accounts, root, window, cx).offering(backends);
            if let Some(dir) = notes {
                chat.keep_notes_in(dir);
            }
            chat.know_project_sign_ins(sign_ins);
            chat
        });
        let panel = cx.new(|cx| ChatPanel::new(chat.clone(), project.clone(), window, cx));
        self.give_tools(&panel, cx);
        let weak = panel.downgrade();
        let subscriptions = [
            cx.subscribe_in(&panel, window, |this, panel, event, window, cx| {
                this.on_chat_panel(panel, event, window, cx);
            }),
            cx.subscribe_in(&chat, window, move |this, _, event, window, cx| {
                this.on_chat(&weak, event, window, cx);
            }),
            cx.observe_in(&panel, window, |this, _, window, cx| {
                this.sync_title(window, cx);
            }),
        ];
        self.chats.push(ChatTab {
            panel: panel.clone(),
            _subscriptions: subscriptions,
        });
        remote::hub(cx).update(cx, |hub, cx| hub.register(&panel, window, cx));
        self.sync_tabs(cx);
        panel
    }

    /// The tab group holding the chat the user last worked in.
    pub(super) fn focused_group(&self, cx: &gpui_kit::App) -> Option<NodeId> {
        let id = PanelId::from(self.active_chat.as_ref()?.entity_id());
        self.dock
            .read(cx)
            .layout(DockPlacement::Center)?
            .find_panel_node(id)
    }

    /// Each running agent's process, under its chat's name.
    pub(super) fn agent_roots(&self, cx: &gpui_kit::App) -> Vec<(SharedString, u32)> {
        self.chats
            .iter()
            .filter_map(|tab| {
                let chat = tab.panel.read(cx).chat().read(cx);
                let title = chat.title().unwrap_or("New session");
                Some((SharedString::from(title.to_owned()), chat.process_id()?))
            })
            .collect()
    }

    /// Whether `panel` is still one of the window's chats.
    pub(crate) fn holds(&self, panel: &Entity<ChatPanel>) -> bool {
        self.chats.iter().any(|tab| tab.panel == *panel)
    }

    pub(crate) fn chat_showing(
        &self,
        session_id: &str,
        cx: &gpui_kit::App,
    ) -> Option<Entity<ChatPanel>> {
        self.chats
            .iter()
            .map(|tab| &tab.panel)
            .find(|panel| panel.read(cx).chat().read(cx).session_id() == Some(session_id))
            .cloned()
    }

    /// Names each chat after its conversation in the stored list, as the
    /// conversations page shows it.
    pub(super) fn sync_titles(&self, project: &Entity<Project>, cx: &mut Context<Self>) {
        let sessions = project.read(cx).sessions().read(cx).sessions().to_vec();
        for tab in &self.chats {
            if tab.panel.read(cx).project() != project {
                continue;
            }
            let chat = tab.panel.read(cx).chat().clone();
            let named = chat.read(cx).session_id().and_then(|id| {
                let list = project.read(cx).sessions().read(cx);
                list.name(id).map(str::to_owned)
            });
            let listed = chat
                .read(cx)
                .session_id()
                .and_then(|id| sessions.iter().find(|session| session.id == id))
                .map(|session| session.title.clone());
            chat.update(cx, |chat, cx| {
                chat.name_from_list(named.as_deref(), listed.as_deref(), cx);
            });
        }
    }

    /// Makes `panel` the chat the user is in, with its tab the one shown.
    /// Both at once: what else the window shows follows the chat, and may
    /// move the tabs from under a click that was still to choose one.
    pub(super) fn go_to_chat(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = PanelId::from(panel.entity_id());
        self.dock
            .update(cx, |dock, cx| dock.select_panel(id, window, cx));
        self.activate(Some(panel.clone()), window, cx);
    }

    /// Shows `panel`'s tab and focuses its chat.
    pub(crate) fn show_chat_panel(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.go_to_chat(panel, window, cx);
        self.focus_active_chat(window, cx);
    }

    pub(super) fn focus_active_chat(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &self.active_chat {
            let chat = panel.read(cx).chat().clone();
            focus(&chat, window, cx);
        }
    }

    /// An open chat in `project`.
    pub(super) fn chats_in(
        &self,
        project: &Entity<Project>,
        cx: &gpui_kit::App,
    ) -> Option<Entity<ChatPanel>> {
        let mut panels = self.chats.iter().map(|tab| &tab.panel);
        panels
            .find(|panel| panel.read(cx).project() == project)
            .cloned()
    }

    /// Moves on to the tab now shown in the active chat's group, so the side
    /// panel never shows the folder of a chat that is out of sight.
    pub(super) fn follow_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(group) = self.focused_group(cx) else {
            return;
        };
        let dock = self.dock.read(cx);
        let shown = dock
            .layout(DockPlacement::Center)
            .and_then(|tree| displayed(tree.root(), Some(group)))
            .and_then(|id| self.chat_in(id));
        if shown.is_some() && shown != self.active_chat {
            self.activate(shown, window, cx);
        }
    }

    pub(super) fn chat_in(&self, id: PanelId) -> Option<Entity<ChatPanel>> {
        let mut panels = self.chats.iter().map(|tab| &tab.panel);
        panels
            .find(|panel| PanelId::from(panel.entity_id()) == id)
            .cloned()
    }

    /// The chat each group of tabs shows, in the dock's order.
    pub(super) fn shown_chats(&self, cx: &gpui_kit::App) -> Vec<Entity<ChatPanel>> {
        let dock = self.dock.read(cx);
        let mut shown = Vec::new();
        if let Some(tree) = dock.layout(DockPlacement::Center) {
            every_displayed(tree.root(), &mut shown);
        }
        shown
            .into_iter()
            .filter_map(|id| self.chat_in(id))
            .collect()
    }

    /// The chat the first group of tabs shows.
    pub(super) fn displayed_chat(&self, cx: &gpui_kit::App) -> Option<Entity<ChatPanel>> {
        let dock = self.dock.read(cx);
        let tree = dock.layout(DockPlacement::Center)?;
        self.chat_in(displayed(tree.root(), None)?)
    }

    fn on_chat(
        &mut self,
        panel: &WeakEntity<ChatPanel>,
        event: &ChatEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_running(cx);
        let Some(panel) = panel.upgrade() else {
            return;
        };
        self.note_account(event, &panel, cx);
        match event {
            ChatEvent::SessionChanged => self.on_session_changed(&panel, window, cx),
            ChatEvent::AccountChanged => {
                self.sync_brand(cx);
                self.sync_tabs(cx);
                self.save_layout(cx);
            }
            ChatEvent::ChoicesChanged | ChatEvent::DraftKept => self.save_layout(cx),
            ChatEvent::NewTab => panel.update(cx, |_, cx| cx.emit(ChatPanelEvent::NewTab)),
            ChatEvent::InstallAgent(_)
            | ChatEvent::ChooseAgentPath(_)
            | ChatEvent::ProviderSignedIn(_)
            | ChatEvent::RunInTerminal { .. } => self.on_cli_request(event, window, cx),
            ChatEvent::LookChanged(look) => self.keep_chat_look(look, window, cx),
            ChatEvent::OpenFile { .. } | ChatEvent::ShowTerminal(_) | ChatEvent::SaveFiles => {
                self.on_link(panel, event, window, cx);
            }
            ChatEvent::TurnEnded { .. } => self.move_if_waiting(&panel, window, cx),
            ChatEvent::TurnStarted => {}
        }
    }

    /// A chat's turn ended, or it shows another conversation.
    fn on_session_changed(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh_project(window, cx);
        let (project, backends) = (panel.read(cx).project().clone(), self.backends.clone());
        project.update(cx, |project, cx| {
            // Going to a file by name needs the ones the turn made, whether
            // or not the panel shows them.
            project.scan_files(window, cx);
            project.reload_sessions(&backends, cx);
        });
        self.sync_tabs(cx);
        self.save_layout(cx);
    }

    /// The user followed what a chat's transcript names, to its project's
    /// files or its session's terminal.
    fn on_link(
        &mut self,
        panel: Entity<ChatPanel>,
        event: &ChatEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ChatEvent::OpenFile { path, line } => {
                self.activate(Some(panel), window, cx);
                self.open_absolute_at(path.clone(), *line, window, cx);
            }
            ChatEvent::ShowTerminal(number) => {
                self.activate(Some(panel), window, cx);
                self.show_terminal(*number, window, cx);
            }
            _ => {
                let project = panel.read(cx).project().clone();
                project.update(cx, |project, cx| project.save_all(window, cx));
            }
        }
    }

    /// A chat asks for something to be done with its harness's CLI.
    fn on_cli_request(&mut self, event: &ChatEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ChatEvent::InstallAgent(agent) => self.install_cli(agent, cx),
            ChatEvent::ChooseAgentPath(agent) => Self::choose_cli_path(agent, window, cx),
            // The terminal belongs to a session; the chat asking has one,
            // and a window without one has nowhere to show it.
            ChatEvent::RunInTerminal { agent, command } => {
                self.sign_in_terminal(agent, command, window, cx);
            }
            ChatEvent::ProviderSignedIn(agent) => self.provider_signed_in(agent, window, cx),
            _ => {}
        }
    }

    /// Tells the conversations pages which conversations have a turn
    /// running.
    pub(super) fn sync_running(&mut self, cx: &mut Context<Self>) {
        let running: HashSet<String> = self
            .chats
            .iter()
            .map(|tab| tab.panel.read(cx).chat().read(cx))
            .filter(|chat| chat.status() == Status::Running)
            .filter_map(|chat| chat.session_id().map(str::to_owned))
            .collect();
        for (project, _) in &self.projects {
            let sessions = project.read(cx).sessions().clone();
            sessions.update(cx, |sessions, cx| sessions.set_running(running.clone(), cx));
        }
    }
}

/// The panel shown by `group`, or by the first group there is.
fn displayed(node: &PaneNode, group: Option<NodeId>) -> Option<PanelId> {
    match node.kind() {
        PaneRef::Split { children, .. } => {
            children.iter().find_map(|child| displayed(child, group))
        }
        PaneRef::Tabs { panels, active_ix } => group
            .is_none_or(|group| group == node.id())
            .then(|| panels.get(active_ix).copied())
            .flatten(),
    }
}

fn every_displayed(node: &PaneNode, shown: &mut Vec<PanelId>) {
    match node.kind() {
        PaneRef::Split { children, .. } => {
            for child in children {
                every_displayed(child, shown);
            }
        }
        PaneRef::Tabs { panels, active_ix } => shown.extend(panels.get(active_ix).copied()),
    }
}

pub(super) fn focus(chat: &Entity<ChatView>, window: &mut Window, cx: &mut gpui_kit::App) {
    chat.read(cx).focus_handle(cx).focus(window, cx);
}
