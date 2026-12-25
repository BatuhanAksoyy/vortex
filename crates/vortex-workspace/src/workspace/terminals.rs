//! The terminals in the browser's place: tabs of shells per session, in the
//! session's folder, some the user's and some the chat's agent's. Placed
//! under the chats while the dock shows more than one, each shown chat has
//! its own terminal under it instead of one for the active chat.

use std::{collections::HashSet, path::Path};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, EntityId, Window,
    component::{WindowExt as _, notification::Notification},
};
use vortex_settings::BrowserPlace;

use super::Workspace;
use crate::{
    chat_panel::ChatPanel,
    config,
    side_panel::Aside,
    terminal::{Home, KeptTerminals, OwnFont, TerminalTabs, TerminalTabsEvent},
};

/// Whether the shown chats each have their terminal under them.
#[derive(Default)]
pub(super) struct TerminalSplit {
    on: bool,
    /// The chats whose own terminal the user closed while the others stay.
    hidden: HashSet<EntityId>,
}

impl Workspace {
    /// The active session's terminals, once it had any.
    pub(super) fn terminal(&self) -> Option<Entity<TerminalTabs>> {
        let chat = self.active_chat.as_ref()?.entity_id();
        self.kept_terminals(chat)
    }

    /// Whether the terminals are drawn under their chats, so not beside
    /// them where the browser goes.
    pub(super) fn terminals_under_chats(&self) -> bool {
        self.terminal_split.on
    }

    fn kept_terminals(&self, chat: EntityId) -> Option<Entity<TerminalTabs>> {
        let mut terminals = self.terminals.iter();
        terminals.find_map(|(id, tabs)| (*id == chat).then(|| tabs.clone()))
    }

    pub(super) fn terminals_to_keep(&self, chat: EntityId, cx: &App) -> Option<KeptTerminals> {
        self.kept_terminals(chat)?.read(cx).to_keep(cx)
    }

    /// Whether the user sees `chat`'s terminals.
    fn terminal_shown(&self, chat: &Entity<ChatPanel>, cx: &App) -> bool {
        if !self.side_panel.is_open(Aside::Terminal) {
            return false;
        }
        if self.terminal_split.on {
            return !self.terminal_split.hidden.contains(&chat.entity_id())
                && self.shown_chats(cx).contains(chat);
        }
        self.active_chat.as_ref() == Some(chat)
    }

    /// Has a tab for each session the terminal is open on with none, and puts
    /// the terminals under their chats while the dock shows more than one
    /// under which the terminal is placed.
    pub(super) fn sync_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.side_panel.is_open(Aside::Terminal);
        let shown = self.shown_chats(cx);
        let below = config::window_settings(self.shown_root.as_deref(), cx)
            .layout
            .terminal
            == BrowserPlace::Bottom;
        self.terminal_split.on = open && below && shown.len() > 1;
        if !self.terminal_split.on {
            self.terminal_split.hidden.clear();
        }
        let height = self.aside_height(window);
        let panels: Vec<_> = self.chats.iter().map(|tab| tab.panel.clone()).collect();
        for panel in panels {
            let under = self.terminal_split.on
                && shown.contains(&panel)
                && !self.terminal_split.hidden.contains(&panel.entity_id());
            let tabs = under.then(|| self.chat_terminals(&panel, window, cx));
            if let Some(tabs) = &tabs {
                tabs.update(cx, |tabs, cx| tabs.come_into_view(window, cx));
            }
            panel.update(cx, |panel, cx| panel.set_terminal_under(tabs, height, cx));
        }
        if let Some(chat) = self.active_chat.clone().filter(|_| open)
            && !self.terminal_split.on
        {
            let tabs = self.chat_terminals(&chat, window, cx);
            tabs.update(cx, |tabs, cx| tabs.come_into_view(window, cx));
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
        let home = Home {
            folder: self.data_dir.as_ref().map(|_| folder),
            scripts: self.data_dir.as_ref().map(|data| data.join("shells")),
        };
        let session = chat.read(cx).chat().clone();
        let tabs = cx.new(|cx| {
            let mut tabs = TerminalTabs::new(home);
            tabs.belong_to(&session, cx);
            tabs
        });
        let events = cx.subscribe_in(
            &tabs,
            window,
            move |this, _, event, window, cx| match event {
                TerminalTabsEvent::Close => this.close_terminal_of(id, window, cx),
                TerminalTabsEvent::Emptied => this.terminals_emptied(id, window, cx),
                TerminalTabsEvent::Changed => this.save_layout(cx),
                TerminalTabsEvent::OpenFile(path, line) => {
                    this.open_absolute_at(path.clone(), *line, window, cx);
                }
                TerminalTabsEvent::OpenPage(url) => this.open_page(url, window, cx),
                TerminalTabsEvent::AddToMessage(quote) => this.quote(quote, window, cx),
            },
        );
        events.detach();
        chat.update(cx, |chat, cx| chat.mark_terminals(&tabs, cx));
        self.terminals.push((id, tabs.clone()));
        tabs
    }

    /// The close button of `chat`'s terminals: under split chats only that
    /// chat's goes.
    fn close_terminal_of(&mut self, chat: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal_split.on {
            self.hide_terminal_of(chat, window, cx);
        } else {
            self.toggle_terminal(window, cx);
        }
    }

    /// As in VS Code, the panel closes with its last shell, and opens again
    /// on a new one. Under split chats, only that chat's terminal closes.
    fn terminals_emptied(&mut self, chat: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal_split.on {
            self.hide_terminal_of(chat, window, cx);
            return;
        }
        let active = self.active_chat.as_ref().map(Entity::entity_id) == Some(chat);
        if active && self.side_panel.is_open(Aside::Terminal) {
            self.side_panel.set_open(Aside::Terminal, false);
            self.save_side_panel(cx);
            self.focus_active_chat(window, cx);
        }
        cx.notify();
    }

    /// Takes `chat`'s terminal from under it; with none left under any
    /// chat, the terminal is closed.
    fn hide_terminal_of(&mut self, chat: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal_split.hidden.insert(chat);
        let shown = self.shown_chats(cx);
        let hidden = &self.terminal_split.hidden;
        if shown
            .iter()
            .all(|panel| hidden.contains(&panel.entity_id()))
        {
            self.side_panel.set_open(Aside::Terminal, false);
            self.save_side_panel(cx);
        }
        self.sync_aside(window, cx);
        self.focus_active_chat(window, cx);
    }

    /// Shows the terminal and runs `command` in a tab of its own, which the
    /// user watches and answers in.
    pub(crate) fn run_in_terminal(
        &mut self,
        command: String,
        finished: Option<async_channel::Sender<()>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        self.in_terminals(window, cx, |tabs, window, cx| {
            tabs.run_visible(command, finished, window, cx);
        })
    }

    /// Opens a tab of the terminal in `folder`.
    pub fn open_terminal_in(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let opened = self.in_terminals(window, cx, |tabs, window, cx| {
            tabs.open_in(folder, window, cx);
        });
        if let Err(told) = opened {
            window.push_notification(Notification::info(told), cx);
        }
    }

    /// Shows the active session's terminal of this number, which it may have
    /// closed by now.
    pub(super) fn show_terminal(
        &mut self,
        number: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let there = self
            .terminal()
            .is_some_and(|tabs| tabs.read(cx).has(number, cx));
        if !there {
            let told = format!("Terminal {number} is closed.");
            window.push_notification(Notification::info(told), cx);
            return;
        }
        let _ = self.in_terminals(window, cx, |tabs, window, cx| {
            tabs.go_to(number, window, cx);
        });
    }

    /// Shows the active session's terminal once `act` is done to it.
    fn in_terminals(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut TerminalTabs, &mut Window, &mut Context<TerminalTabs>),
    ) -> Result<(), &'static str> {
        let Some(chat) = self.active_chat.clone() else {
            return Err("Open a session first: the terminal belongs to it.");
        };
        let tabs = self.chat_terminals(&chat, window, cx);
        tabs.update(cx, |tabs, cx| act(tabs, window, cx));
        self.terminal_split.hidden.remove(&chat.entity_id());
        self.side_panel.set_open(Aside::Terminal, true);
        self.uncover_chats(cx);
        self.save_side_panel(cx);
        self.sync_aside(window, cx);
        Ok(())
    }

    pub(super) fn sign_in_terminal(
        &mut self,
        agent: &'static str,
        command: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (done, result) = async_channel::bounded(1);
        if self
            .run_in_terminal(command.to_owned(), Some(done), window, cx)
            .is_err()
        {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            if result.recv().await.is_err() {
                return;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.provider_signed_in(agent, window, cx);
            });
        })
        .detach();
    }

    pub(super) fn provider_signed_in(
        &self,
        agent: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for tab in &self.chats {
            let chat = tab.panel.read(cx).chat().clone();
            if chat.read(cx).agent_name() == agent {
                chat.update(cx, |chat, cx| chat.provider_signed_in(agent, window, cx));
            }
        }
    }

    /// Marks the agent's work in `chat`'s terminals seen when the user sees
    /// them.
    pub(super) fn terminal_seen_if_shown(
        &self,
        chat: &Entity<ChatPanel>,
        tabs: &Entity<TerminalTabs>,
        cx: &mut Context<Self>,
    ) {
        if self.terminal_shown(chat, cx) {
            tabs.update(cx, |tabs, _| tabs.seen());
        }
    }

    /// Looks for words in the terminal shown.
    pub fn find_in_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.side_panel.is_open(Aside::Terminal);
        if let Some(tabs) = self.terminal().filter(|_| open) {
            tabs.update(cx, |tabs, cx| tabs.find(window, cx));
        }
    }

    pub fn terminal_zoom_in(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        OwnFont::zoom(Some(1.), cx);
    }

    pub fn terminal_zoom_out(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        OwnFont::zoom(Some(-1.), cx);
    }

    pub fn terminal_zoom_reset(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        OwnFont::zoom(None, cx);
    }

    pub fn toggle_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.project(cx).is_none() {
            Self::needs_project(window, cx);
            return;
        }
        if self.terminal_split.on
            && let Some(chat) = self.active_chat.as_ref().map(Entity::entity_id)
            && !self.terminal_split.hidden.remove(&chat)
        {
            self.hide_terminal_of(chat, window, cx);
            return;
        }
        let open = !self.side_panel.is_open(Aside::Terminal) || self.terminal_split.on;
        self.side_panel.set_open(Aside::Terminal, open);
        // Opened while the side panel fills the window, it would not show.
        self.uncover_chats(cx);
        self.save_side_panel(cx);
        self.sync_aside(window, cx);
        match self.terminal().filter(|_| open) {
            Some(tabs) => tabs.update(cx, |tabs, cx| {
                tabs.wake(window, cx);
                tabs.focus_content(window, cx);
            }),
            None => self.focus_active_chat(window, cx),
        }
    }

    /// Keeps the height a drag under a chat left its terminal with, which
    /// the next terminal under a chat or under all of them starts at.
    pub(super) fn keep_terminal_height(&mut self, height: f32, cx: &mut Context<Self>) {
        self.side_panel.aside_bottom = Some(height);
        self.save_side_panel(cx);
    }
}
