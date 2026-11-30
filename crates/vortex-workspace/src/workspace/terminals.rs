//! The terminals in the browser's place: tabs of shells per session, in the
//! session's folder, some the user's and some the chat's agent's.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, EntityId, Window};

use super::Workspace;
use crate::{
    chat_panel::ChatPanel,
    side_panel::Aside,
    terminal::{TerminalTabs, TerminalTabsEvent},
};

impl Workspace {
    /// The active session's terminals, once it had any.
    pub(super) fn terminal(&self) -> Option<Entity<TerminalTabs>> {
        let chat = self.active_chat.as_ref()?.entity_id();
        self.kept_terminals(chat)
    }

    fn kept_terminals(&self, chat: EntityId) -> Option<Entity<TerminalTabs>> {
        let mut terminals = self.terminals.iter();
        terminals.find_map(|(id, tabs)| (*id == chat).then(|| tabs.clone()))
    }

    /// Opens a shell for the active session when the terminal is open on it
    /// with none.
    pub(super) fn sync_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.side_panel.aside == Some(Aside::Terminal);
        if let Some(chat) = self.active_chat.clone().filter(|_| open) {
            let tabs = self.chat_terminals(&chat, window, cx);
            tabs.update(cx, |tabs, cx| tabs.shown(window, cx));
        }
        cx.notify();
    }

    /// The chat's terminals, made the first time they are needed.
    pub(super) fn chat_terminals(
        &mut self,
        chat: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TerminalTabs> {
        let id = chat.entity_id();
        if let Some(tabs) = self.kept_terminals(id) {
            return tabs;
        }
        let folder = chat.read(cx).project().read(cx).root().to_owned();
        let folder = self.data_dir.as_ref().map(|_| folder);
        let tabs = cx.new(|_| TerminalTabs::new(folder));
        let events = cx.subscribe_in(
            &tabs,
            window,
            move |this, _, event, window, cx| match event {
                TerminalTabsEvent::Close => this.toggle_terminal(window, cx),
                TerminalTabsEvent::Emptied => this.terminals_emptied(id, window, cx),
            },
        );
        events.detach();
        self.terminals.push((id, tabs.clone()));
        tabs
    }

    /// As in VS Code, the panel closes with its last shell, and opens again
    /// on a new one.
    fn terminals_emptied(&mut self, chat: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.active_chat.as_ref().map(Entity::entity_id) == Some(chat);
        if active && self.side_panel.aside == Some(Aside::Terminal) {
            self.side_panel.aside = None;
            self.save_side_panel(cx);
            self.focus_active_chat(window, cx);
        }
        cx.notify();
    }

    pub fn toggle_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.project(cx).is_none() {
            Self::needs_project(window, cx);
            return;
        }
        let open = self.side_panel.aside != Some(Aside::Terminal);
        self.side_panel.aside = open.then_some(Aside::Terminal);
        // Opened while the side panel fills the window, it would not show.
        self.uncover_chats();
        self.save_side_panel(cx);
        self.sync_aside(window, cx);
        match self.terminal().filter(|_| open) {
            Some(tabs) => tabs.update(cx, |tabs, cx| tabs.focus_content(window, cx)),
            None => self.focus_active_chat(window, cx),
        }
    }
}
