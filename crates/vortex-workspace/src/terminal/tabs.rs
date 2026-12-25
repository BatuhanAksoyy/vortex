//! A session's terminals, in tabs: the user's and those the chat's agent
//! opened, which say so.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, EventEmitter, Pixels, ScrollHandle, Subscription, Window, px,
};
use vortex_chat::{
    ChatView, Quote,
    alert::{self, Choice},
};

use super::{Home, TerminalPanel, TerminalPanelEvent};

pub enum TerminalTabsEvent {
    Close,
    /// The last tab closed.
    Emptied,
    /// Its tabs are not those kept for the next start.
    Changed,
    /// A file named on a screen, and its line from 0.
    OpenFile(PathBuf, Option<u32>),
    /// The page of a server on this computer.
    OpenPage(String),
    AddToMessage(Quote),
}

pub struct TerminalTabs {
    pub(super) home: Home,
    pub(super) tabs: Vec<Entity<TerminalPanel>>,
    pub(super) active: usize,
    /// The tabs in view, side by side from the left; the active one is
    /// among them. Held as the tabs, not their places, which closing another
    /// tab moves.
    pub(super) shown: Vec<Entity<TerminalPanel>>,
    /// Of the whole panel, as it was laid out last.
    pub(super) width: Pixels,
    /// Brings the active tab into view.
    pub(super) strip: ScrollHandle,
    /// The number the next tab gets. Numbers are not reused while a tab is
    /// open, so one the agent kept does not come to name another tab; with
    /// every tab closed, counting starts again.
    pub(super) next: u32,
    /// The harness the chat's agent runs on, as its tabs name it.
    pub(super) agent: &'static str,
    /// Whether the agent ran, typed or closed something the user has not
    /// looked at since.
    pub(super) unseen: bool,
    /// The session these terminals belong to, named in the tab bar since the
    /// panel changes with the active chat.
    pub(super) session: Option<(Entity<ChatView>, Subscription)>,
}

impl EventEmitter<TerminalTabsEvent> for TerminalTabs {}

impl TerminalTabs {
    /// Tabs whose shells start in `folder`; without one, they run none.
    pub fn new(home: Home) -> Self {
        Self {
            home,
            tabs: Vec::new(),
            active: 0,
            shown: Vec::new(),
            width: px(0.),
            strip: ScrollHandle::new(),
            next: 1,
            agent: "The agent",
            unseen: false,
            session: None,
        }
    }

    /// Names `chat`, whose title may change, as the session these belong to.
    pub fn belong_to(&mut self, chat: &Entity<ChatView>, cx: &mut Context<Self>) {
        let watch = cx.observe(chat, |_, _, cx| cx.notify());
        self.session = Some((chat.clone(), watch));
    }

    pub fn count(&self) -> usize {
        self.tabs.len()
    }

    /// How many run a program that closing them would end.
    pub fn busy(&self, cx: &App) -> usize {
        let busy = self.tabs.iter().filter(|tab| tab.read(cx).is_busy());
        busy.count()
    }

    /// Whether something is going on in one: a command runs, or the agent
    /// opened it. A shell alone, which opens by itself, is nothing to tell.
    pub fn at_work(&self, cx: &App) -> bool {
        self.tabs.iter().any(|tab| {
            let tab = tab.read(cx);
            let unknown = tab.running() && !tab.work.is_told();
            tab.work.running().is_some() || tab.opener().is_some() || unknown
        })
    }

    pub fn is_unseen(&self) -> bool {
        self.unseen
    }

    /// The user sees the terminals now.
    pub fn seen(&mut self) {
        self.unseen = false;
    }

    /// The user sees the tabs now; with none, there is one that starts its
    /// shell once they press a key.
    pub fn come_into_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.seen();
        if self.tabs.is_empty() {
            let home = self.home.clone();
            self.add(home, None, window, cx);
        }
    }

    /// The user asked for the terminal: a shell runs in the tab shown.
    pub fn wake(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.come_into_view(window, cx);
        if let Some(panel) = self.tabs.get(self.active) {
            panel.update(cx, |panel, cx| panel.start_if_fresh(window, cx));
        }
    }

    /// Names the harness the chat's agent runs on, such as `Codex`.
    pub fn set_agent(&mut self, title: &'static str) {
        self.agent = title;
    }

    /// Opens a tab and shows it; `opener` names the agent that opened it.
    pub fn open(
        &mut self,
        opener: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TerminalPanel> {
        let panel = self.add(self.home.clone(), opener, window, cx);
        panel.update(cx, |panel, cx| panel.start(window, cx));
        cx.emit(TerminalTabsEvent::Changed);
        panel
    }

    /// Opens a tab with its shell in `folder`, ready to type in.
    pub fn open_in(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.add(self.home.at(Some(folder)), None, window, cx);
        panel.update(cx, |panel, cx| panel.start(window, cx));
        self.focus_content(window, cx);
        cx.emit(TerminalTabsEvent::Changed);
    }

    /// A tab with no shell yet, in the place of the active one.
    pub(super) fn add(
        &mut self,
        home: Home,
        opener: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TerminalPanel> {
        let number = self.next;
        self.next += 1;
        let panel = cx.new(|cx| TerminalPanel::new(home, number, opener, window, cx));
        Self::follow(&panel, window, cx);
        let before = self.tabs.get(self.active).cloned();
        self.tabs.push(panel.clone());
        self.active = self.tabs.len() - 1;
        self.show_active(before.as_ref());
        self.reveal_active();
        cx.notify();
        panel
    }

    pub(super) fn follow(
        panel: &Entity<TerminalPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let events = cx.subscribe_in(panel, window, |this, panel, event, window, cx| {
            // One moved to another session's is that one's to follow.
            if !this.tabs.contains(panel) {
                return;
            }
            match event {
                TerminalPanelEvent::ShellExited => this.remove(panel, window, cx),
                TerminalPanelEvent::Focused => this.went_to(panel, cx),
                TerminalPanelEvent::WorkChanged => {
                    cx.emit(TerminalTabsEvent::Changed);
                    cx.notify();
                }
                TerminalPanelEvent::OpenFile(path, line) => {
                    cx.emit(TerminalTabsEvent::OpenFile(path.clone(), *line));
                }
                TerminalPanelEvent::OpenPage(url) => {
                    cx.emit(TerminalTabsEvent::OpenPage(url.clone()));
                }
                TerminalPanelEvent::AddToMessage(quote) => {
                    cx.emit(TerminalTabsEvent::AddToMessage(quote.clone()));
                }
            }
        });
        events.detach();
    }

    pub(super) fn reveal_active(&self) {
        self.strip.scroll_to_item(self.active);
    }

    pub(super) fn tabs(&self) -> &[Entity<TerminalPanel>] {
        &self.tabs
    }

    pub fn has(&self, number: u32, cx: &App) -> bool {
        self.numbered(number, cx).is_some()
    }

    pub fn go_to(&mut self, number: u32, window: &mut Window, cx: &mut Context<Self>) {
        let mut tabs = self.tabs.iter();
        if let Some(at) = tabs.position(|tab| tab.read(cx).number() == number) {
            self.activate(at, window, cx);
        }
    }

    pub(super) fn numbered(&self, number: u32, cx: &App) -> Option<Entity<TerminalPanel>> {
        let mut tabs = self.tabs.iter();
        tabs.find(|panel| panel.read(cx).number() == number)
            .cloned()
    }

    /// Closes the tab, which ends its shell.
    pub(super) fn remove(
        &mut self,
        panel: &Entity<TerminalPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|tab| tab == panel) else {
            return;
        };
        let focused = panel.read(cx).focus.contains_focused(window, cx);
        let active = self.tabs.get(self.active).cloned();
        self.tabs.remove(index);
        self.shown.retain(|shown| shown != panel);
        // The active one stays; without it, one in view, or its neighbor.
        let next = active.filter(|active| active != panel);
        let next = next.as_ref().or(self.shown.last());
        let next = next.and_then(|next| self.tabs.iter().position(|tab| tab == next));
        self.active = next.unwrap_or(index.min(self.tabs.len().saturating_sub(1)));
        self.show_active(None);
        self.reveal_active();
        if self.tabs.is_empty() {
            self.next = 1;
            cx.emit(TerminalTabsEvent::Emptied);
        } else if focused {
            self.focus_content(window, cx);
        }
        cx.emit(TerminalTabsEvent::Changed);
        cx.notify();
    }

    /// Closes the tab the user asked to, asking first when a program still
    /// runs in it. The shell ending on its own and the agent closing a tab
    /// go through [`Self::remove`] and are not asked.
    pub(super) fn close(
        &mut self,
        panel: &Entity<TerminalPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_all(vec![panel.clone()], window, cx);
    }

    /// Closes every tab but `keep`, which stays, so the panel does not close.
    pub(super) fn remove_others(
        &mut self,
        keep: &Entity<TerminalPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let others = self.tabs.iter().filter(|tab| *tab != keep).cloned();
        self.close_all(others.collect(), window, cx);
    }

    fn close_all(
        &mut self,
        panels: Vec<Entity<TerminalPanel>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if panels.iter().any(|panel| panel.read(cx).is_busy()) {
            ask_to_end(panels, window, cx);
            return;
        }
        self.remove_all(&panels, window, cx);
    }

    fn remove_all(
        &mut self,
        panels: &[Entity<TerminalPanel>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for panel in panels {
            self.remove(panel, window, cx);
        }
    }

    pub(super) fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.tabs.get(self.active).cloned();
        self.active = index.min(self.tabs.len().saturating_sub(1));
        self.show_active(before.as_ref());
        self.reveal_active();
        self.focus_content(window, cx);
        cx.notify();
    }

    pub(super) fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open(None, window, cx);
        self.focus_content(window, cx);
    }

    pub fn focus_content(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.tabs.get(self.active) {
            panel.update(cx, |panel, cx| panel.focus_content(window, cx));
        }
    }

    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        let mut tabs = self.tabs.iter();
        tabs.any(|panel| panel.read(cx).focus.contains_focused(window, cx))
    }

    /// What is selected in the one the keyboard is in.
    pub fn selected(&self, cx: &App) -> Option<Quote> {
        self.tabs.get(self.active)?.read(cx).selected()
    }

    /// Looks for words in the one the keyboard is in.
    pub fn find(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.tabs.get(self.active) {
            panel.update(cx, |panel, cx| panel.find(window, cx));
        }
    }
}

fn ask_to_end(
    panels: Vec<Entity<TerminalPanel>>,
    window: &mut Window,
    cx: &mut Context<TerminalTabs>,
) {
    let tabs = cx.entity().downgrade();
    let (title, description) = if let [panel] = panels.as_slice() {
        (
            format!("Close terminal {}?", panel.read(cx).number()),
            "A program is still running in it. Closing the terminal ends it.",
        )
    } else {
        (
            format!("Close {} terminals?", panels.len()),
            "A program is still running in one of them. Closing the terminals ends it.",
        )
    };
    let end = Choice::new("end-terminals", "Close Terminal", move |window, cx| {
        let _ = tabs.update(cx, |tabs, cx| tabs.remove_all(&panels, window, cx));
    });
    let choices = vec![Choice::cancel("keep-terminals"), end.main().danger()];
    alert::ask(title, description, choices, window, cx);
}
