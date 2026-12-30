//! A session's browser tabs: each is a browser of its own, as each of the
//! terminal's tabs is a shell, and the panel shows the open one.

use std::{cell::RefCell, collections::HashSet, path::PathBuf, rc::Rc};

use async_channel::Sender;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Context, Entity, EventEmitter, Focusable as _, Pixels, ScrollHandle,
    Subscription, Window, px,
};
use vortex_bridge::{Browse, Reply, TabAction, Tabs};
use vortex_chat::ChatView;

use super::{Browser, BrowserEvent, frame::Frame, popups::PageWindow};

mod keeping;
mod moving;
mod opened;
mod strip;

pub use keeping::KeptBrowser;
pub use strip::Pin;

struct BrowserTab {
    /// Its number, which the agent names it by. A number is not used again
    /// while the tab's session lives.
    number: u32,
    browser: Entity<Browser>,
    /// The tab whose page opened this one.
    opener: Option<u32>,
    _events: [Subscription; 3],
}

pub struct BrowserTabs {
    profile: Option<PathBuf>,
    /// The sites the user let the agent use, for every tab of the chat.
    approved: Rc<RefCell<HashSet<String>>>,
    tabs: Vec<BrowserTab>,
    /// The tab the user sees.
    active: usize,
    /// The tab the agent's calls go to: the one it opened or selected last,
    /// wherever the user looks meanwhile, so a `ref` from its snapshot stays
    /// the page's. The tab that is open until it chooses one.
    agent_tab: Option<u32>,
    next: u32,
    /// Whether the panel shows the tabs.
    shown: bool,
    /// The harness the chat's agent runs on, as the tabs' pages name it.
    agent: &'static str,
    /// Where the tabs are shown.
    frame: Frame,
    /// The window they live in.
    home: AnyWindowHandle,
    /// The session they belong to, named beside the tabs.
    session: Option<(Entity<ChatView>, Subscription)>,
    /// Whether they stay in the panel, or `None` with no other session's to
    /// make way for.
    pin: Option<Pin>,
    /// The panel's width when last laid out.
    width: Pixels,
    strip: ScrollHandle,
}

/// What the tabs say of their browsers, so the panel's owner hears of them.
impl EventEmitter<BrowserEvent> for BrowserTabs {}

impl BrowserTabs {
    /// Tabs whose pages keep their data in `profile`, with one tab open.
    pub fn new(profile: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut tabs = Self {
            profile,
            approved: Rc::default(),
            tabs: Vec::new(),
            active: 0,
            agent_tab: None,
            next: 1,
            shown: false,
            agent: "",
            frame: Frame::default(),
            home: window.window_handle(),
            session: None,
            pin: None,
            width: px(0.),
            strip: ScrollHandle::new(),
        };
        tabs.open(window, cx);
        tabs
    }

    /// The open tab's browser.
    pub fn active(&self) -> Option<&Entity<Browser>> {
        self.tabs.get(self.active).map(|tab| &tab.browser)
    }

    /// Names the harness the chat's agent runs on, such as `Codex`.
    pub fn set_agent(&mut self, title: &'static str) {
        self.agent = title;
    }

    /// Opens a tab and switches to it.
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Browser> {
        let browser = self.insert(self.tabs.len(), None, window, cx);
        self.select(self.tabs.len() - 1, window, cx);
        browser
    }

    /// Puts a tab at `at`, leaving the user where they are.
    fn insert(
        &mut self,
        at: usize,
        opener: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Browser> {
        let (profile, approved) = (self.profile.clone(), self.approved.clone());
        let browser = cx.new(|cx| Browser::new(profile, approved, window, cx));
        let number = self.next;
        self.next += 1;
        let events = [
            cx.subscribe(&browser, |_, _, event: &BrowserEvent, cx| {
                cx.emit(event.clone());
            }),
            cx.subscribe(&browser, move |this, _, event: &PageWindow, cx| {
                this.on_page_window(number, event, cx);
            }),
            // So the tab's name follows the address.
            cx.observe(&browser, |_, _, cx| cx.notify()),
        ];
        let tab = BrowserTab {
            number,
            browser: browser.clone(),
            opener,
            _events: events,
        };
        if at <= self.active && !self.tabs.is_empty() {
            self.active += 1;
        }
        self.tabs.insert(at, tab);
        browser
    }

    /// Shows `url`: in the open tab when that is empty, else in a new one.
    pub fn show_page(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let empty = self.active().filter(|browser| browser.read(cx).is_empty());
        let browser = match empty.cloned() {
            Some(browser) => browser,
            None => self.open(window, cx),
        };
        browser.update(cx, |browser, cx| browser.go_to_link(url, window, cx));
    }

    /// Switches the user's view to tab `index`. The keyboard stays where it
    /// is: only the user's own clicks move it, and the agent also selects.
    fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active = index.min(self.tabs.len().saturating_sub(1));
        self.strip.scroll_to_item(self.active);
        self.sync_shown(window, cx);
        cx.emit(BrowserEvent::Moved);
        cx.notify();
    }

    /// Whether a tab has a page.
    pub fn has_page(&self, cx: &App) -> bool {
        self.tabs.iter().any(|tab| !tab.browser.read(cx).is_empty())
    }

    /// The tab the agent's calls go to.
    fn agent_index(&self) -> usize {
        let named = self.agent_tab.and_then(|number| self.position(number));
        named.unwrap_or(self.active)
    }

    fn position(&self, number: u32) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.number == number)
    }

    /// Shows the open tab's page when the panel is shown, and no other.
    pub fn set_shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = shown;
        self.sync_shown(window, cx);
    }

    fn sync_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (index, tab) in self.tabs.iter().enumerate() {
            let show = self.shown && index == self.active;
            tab.browser
                .update(cx, |browser, cx| browser.set_shown(show, window, cx));
        }
    }

    pub fn focus_content(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(browser) = self.active() {
            browser.update(cx, |browser, cx| browser.focus_content(window, cx));
        }
    }

    /// Closes tab `number`; closing the last leaves a new empty one, so the
    /// panel always has a page to enter an address in.
    pub fn close(&mut self, number: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.position(number) else {
            return;
        };
        let focused = self.tabs[index]
            .browser
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx);
        let closed = self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.open(window, cx);
            return;
        }
        let back = closed.opener.filter(|it| self.position(*it).is_some());
        if self.agent_tab == Some(number) {
            self.agent_tab = back;
        }
        if index == self.active
            && let Some(opener) = back.and_then(|it| self.position(it))
        {
            self.active = opener;
        } else if index < self.active || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.select(self.active, window, cx);
        if focused {
            self.focus_content(window, cx);
        }
    }

    /// The site the agent waits for the user's leave on, in the first tab
    /// that has one.
    pub fn waiting_site(&self, cx: &App) -> Option<String> {
        let mut sites = self
            .tabs
            .iter()
            .map(|tab| tab.browser.read(cx).waiting_site());
        sites.find_map(|site| site.map(str::to_owned))
    }

    /// Answers the question about the site `waiting_site` names, as the
    /// panel's own buttons do.
    pub fn decide_site(&mut self, allow: bool, window: &mut Window, cx: &mut Context<Self>) {
        let asking = self
            .tabs
            .iter()
            .find(|tab| tab.browser.read(cx).waiting_site().is_some())
            .map(|tab| tab.browser.clone());
        if let Some(browser) = asking {
            browser.update(cx, |browser, cx| browser.decide(allow, window, cx));
        }
    }

    /// Does what the agent asks: the tabs' own calls here, every other for
    /// the tab that is open.
    pub fn serve(
        &mut self,
        request: Browse,
        reply: Sender<Reply>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(home) = self.elsewhere(window) {
            Self::serve_in(home, request, reply, cx);
            return;
        }
        let Browse::Tabs(tabs) = request else {
            self.serve_open(request, reply, window, cx);
            return;
        };
        self.serve_tabs(&tabs, reply, window, cx);
    }

    fn serve_open(
        &mut self,
        request: Browse,
        reply: Sender<Reply>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(browser) = self
            .tabs
            .get(self.agent_index())
            .map(|tab| tab.browser.clone())
        else {
            let _ = reply.try_send(Reply::failed("The browser has no tab."));
            return;
        };
        let agent = self.agent;
        browser.update(cx, |browser, cx| {
            browser.set_agent(agent);
            // An agent also opens pages in chats that are never shown.
            browser.close_when_unused(window, cx);
            browser.serve(request, reply, window, cx);
        });
    }

    fn serve_tabs(
        &mut self,
        call: &Tabs,
        reply: Sender<Reply>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = call
            .tab
            .map_or(Some(self.agent_index()), |tab| self.position(tab));
        let Some(index) = index else {
            let _ = reply.try_send(Reply::failed("There is no such tab; see `list`."));
            return;
        };
        match call.action {
            TabAction::List => {
                let _ = reply.try_send(Reply::text(self.list(cx)));
            }
            TabAction::Select => {
                self.agent_tab = Some(self.tabs[index].number);
                self.select(index, window, cx);
                let _ = reply.try_send(Reply::text(self.list(cx)));
            }
            TabAction::Close => {
                let number = self.tabs[index].number;
                self.close(number, window, cx);
                let _ = reply.try_send(Reply::text(self.list(cx)));
            }
            TabAction::Open => {
                self.open(window, cx);
                self.agent_tab = self.tabs.last().map(|tab| tab.number);
                match call.url.clone() {
                    Some(url) => self.serve_open(Browse::Navigate { url }, reply, window, cx),
                    None => {
                        let _ = reply.try_send(Reply::text(self.list(cx)));
                    }
                }
            }
        }
    }

    /// The tabs, one to a line, the open one marked.
    fn list(&self, cx: &Context<Self>) -> String {
        let lines: Vec<String> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let mut marks = Vec::new();
                if index == self.active {
                    marks.push("open");
                }
                if index == self.agent_index() {
                    marks.push("yours");
                }
                let marks = if marks.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", marks.join(", "))
                };
                format!("{}: {}{marks}", tab.number, tab.browser.read(cx).label())
            })
            .collect();
        format!("{}\n{}", lines.join("\n"), super::agent::CAUTION)
    }
}

#[cfg(test)]
mod tests;
