//! The commands that open, close and go through the window's sessions.

use gpui_kit::{App, Context, Entity, Window};

use vortex_chat::ChatView;

use super::{Destination as Elsewhere, Workspace};
use crate::{
    chat_panel::{ChatPanel, ChatPanelEvent},
    commands::{OpenProject, ShowSession},
    pickers::Destination,
    project::folder_name,
};

impl Workspace {
    /// Beside the active one; without any, a folder is asked for first.
    pub fn new_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_chat.is_some() {
            self.ask_active_chat(ChatPanelEvent::NewTab, cx);
        } else {
            self.prompt_open_folder(window, cx);
        }
    }

    pub fn new_worktree_session(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.ask_active_chat(ChatPanelEvent::NewWorktree, cx);
    }

    pub fn close_session(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.ask_active_chat(ChatPanelEvent::Close, cx);
    }

    pub fn close_other_sessions(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.ask_active_chat(ChatPanelEvent::CloseOthers, cx);
    }

    pub fn move_to_new_window(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.ask_active_chat(ChatPanelEvent::MoveTo(Elsewhere::New), cx);
    }

    pub fn split_session_right(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.ask_active_chat(ChatPanelEvent::SplitRight, cx);
    }

    pub fn split_session_down(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.ask_active_chat(ChatPanelEvent::SplitDown, cx);
    }

    pub fn next_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_group(false, window, cx);
    }

    pub fn previous_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_group(true, window, cx);
    }

    pub fn next_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.sessions_after_active().next();
        self.go_to_session(next, window, cx);
    }

    pub fn previous_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.sessions_after_active().last();
        self.go_to_session(previous, window, cx);
    }

    /// The next session whose agent waits for an answer.
    pub fn next_waiting_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = self
            .sessions_after_active()
            .find(|panel| panel.read(cx).is_waiting(cx));
        self.go_to_session(waiting, window, cx);
    }

    /// What the command palette goes to by name: every open session, those
    /// that wait for the user first, and the folders to open.
    pub(super) fn palette_places(&self, cx: &App) -> Vec<Destination> {
        let mut panels: Vec<_> = self.chats.iter().map(|tab| &tab.panel).collect();
        panels.sort_by_key(|panel| !panel.read(cx).is_waiting(cx));
        let sessions = panels.into_iter().map(|panel| {
            let shown = panel.read(cx);
            let title = shown.chat().read(cx).title().unwrap_or("New session");
            let project = shown.project().read(cx).name();
            Destination {
                label: format!("Go to: {title} · {project}").into(),
                action: Box::new(ShowSession(panel.entity_id().as_u64())),
            }
        });
        let folders = self
            .folders_to_pick()
            .into_iter()
            .filter(|folder| folder.is_dir())
            .map(|folder| Destination {
                label: format!("Open Project: {}", folder_name(&folder)).into(),
                action: Box::new(OpenProject(folder)),
            });
        sessions.chain(folders).collect()
    }

    /// Shows the session the palette calls `id`.
    pub fn show_session(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.chats.iter().map(|tab| &tab.panel);
        let mut panel = panel.filter(|panel| panel.entity_id().as_u64() == id);
        let panel = panel.next().cloned();
        self.go_to_session(panel, window, cx);
    }

    /// Has the active chat do something.
    pub fn in_chat(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut ChatView, &mut Context<ChatView>),
    ) {
        if let Some(panel) = &self.active_chat {
            let chat = panel.read(cx).chat().clone();
            chat.update(cx, act);
        }
    }

    /// Does what the active chat's own button for `event` does.
    fn ask_active_chat(&self, event: ChatPanelEvent, cx: &mut Context<Self>) {
        if let Some(panel) = &self.active_chat {
            panel.update(cx, |_, cx| cx.emit(event));
        }
    }

    /// Every other session, from the one opened after the active one round
    /// to the one before it.
    fn sessions_after_active(&self) -> impl Iterator<Item = Entity<ChatPanel>> {
        let panels: Vec<_> = self.chats.iter().map(|tab| tab.panel.clone()).collect();
        let active = panels
            .iter()
            .position(|panel| Some(panel) == self.active_chat.as_ref());
        let (from, count) = active.map_or((0, 0), |active| (active + 1, panels.len()));
        (from..from + count.saturating_sub(1)).map(move |index| panels[index % count].clone())
    }

    fn go_to_session(
        &mut self,
        panel: Option<Entity<ChatPanel>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = panel {
            self.show_chat_panel(&panel, window, cx);
        }
    }
}
