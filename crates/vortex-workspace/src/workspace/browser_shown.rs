//! Which session's browser the panel shows. A session with no page does not
//! take the panel from the one whose page the user looks at beside it, and
//! a pinned browser stays wherever the user goes.

use gpui_kit::{App, Context, Entity, EntityId, Window};

use super::Workspace;
use crate::{
    browser::{BrowserTabs, KeptBrowser, Pin},
    chat_panel::ChatPanel,
    side_panel::Aside,
};

/// Chats, by whose browser it is.
#[derive(Debug, Default)]
pub(super) struct BrowserShown {
    /// The one the user opened the panel for, which may have no page yet.
    asked: Option<EntityId>,
    /// The one shown last.
    last: Option<EntityId>,
    pinned: Option<EntityId>,
}

impl Workspace {
    pub(super) fn browser_of(&self, chat: EntityId) -> Option<&Entity<BrowserTabs>> {
        let mut browsers = self.browsers.iter();
        browsers.find_map(|(id, browser)| (*id == chat).then_some(browser))
    }

    /// The session whose browser `tabs` are.
    pub(super) fn chat_of_browser(&self, tabs: &Entity<BrowserTabs>) -> Option<Entity<ChatPanel>> {
        let mut browsers = self.browsers.iter();
        let (chat, _) = browsers.find(|(_, browser)| browser == tabs)?;
        let mut chats = self.chats.iter().map(|tab| &tab.panel);
        chats.find(|panel| panel.entity_id() == *chat).cloned()
    }

    /// The browser of the session the user is in, once it was needed.
    pub(super) fn own_browser(&self) -> Option<&Entity<BrowserTabs>> {
        self.browser_of(self.active_chat.as_ref()?.entity_id())
    }

    /// The browser in the panel, while the panel is open and has one to
    /// show.
    pub(super) fn browser(&self, cx: &App) -> Option<&Entity<BrowserTabs>> {
        let open = self.side_panel.is_open(Aside::Browser);
        self.browser_of(self.browser_chat(cx).filter(|_| open)?)
    }

    fn browser_chat(&self, cx: &App) -> Option<EntityId> {
        let shown = &self.browser_windows.shown;
        let here = |chat: &EntityId| {
            let tabs = self.browser_of(*chat);
            tabs.is_some_and(|tabs| !tabs.read(cx).is_detached())
        };
        if let Some(pinned) = shown.pinned.filter(here) {
            return Some(pinned);
        }
        let active = self.active_chat.as_ref()?.entity_id();
        let used = self
            .browser_of(active)
            .is_some_and(|tabs| tabs.read(cx).has_page(cx));
        if (used || shown.asked == Some(active)) && here(&active) {
            return Some(active);
        }
        let in_view = |chat: &EntityId| {
            let mut chats = self.shown_chats(cx).into_iter();
            chats.any(|shown| shown.entity_id() == *chat)
        };
        shown.last.filter(here).filter(in_view)
    }

    /// The panel is for the session the user is in from now on, whether or
    /// not its browser has a page.
    pub(super) fn ask_for_browser(&mut self) {
        self.browser_windows.shown.asked = self.active_chat.as_ref().map(Entity::entity_id);
    }

    pub(super) fn show_own_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browser_windows.shown.pinned = None;
        self.ask_for_browser();
        self.sync_aside(window, cx);
        self.focus_browser(window, cx);
    }

    pub(super) fn toggle_browser_pin(
        &mut self,
        tabs: &Entity<BrowserTabs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chat = self.chat_of_browser(tabs).map(|chat| chat.entity_id());
        let pinned = &mut self.browser_windows.shown.pinned;
        *pinned = chat.filter(|chat| *pinned != Some(*chat));
        self.sync_aside(window, cx);
    }

    /// Follows the user to the session they are in while the panel is open.
    pub(super) fn sync_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.side_panel.is_open(Aside::Browser);
        if let Some(chat) = self.active_chat.clone().filter(|_| open)
            && self.browser_windows.shown.asked == Some(chat.entity_id())
        {
            self.chat_browser(&chat, window, cx);
        }
        let chat = self.browser_chat(cx).filter(|_| open);
        if open {
            self.browser_windows.shown.last = chat;
        }
        let active = self.active_chat.as_ref().map(Entity::entity_id);
        let several = self.chats.len() > 1;
        for (id, browser) in &self.browsers {
            // A window of their own shows them whatever chat is in front.
            if browser.read(cx).is_detached() {
                continue;
            }
            let pin = if self.browser_windows.shown.pinned == Some(*id) {
                Pin::Pinned
            } else if active == Some(*id) {
                Pin::Free
            } else {
                Pin::Other
            };
            browser.update(cx, |tabs, cx| {
                tabs.set_pin(several.then_some(pin), cx);
                tabs.set_shown(chat == Some(*id), window, cx);
            });
        }
        cx.notify();
    }

    /// The chat's browser, made the first time it is needed.
    pub(super) fn chat_browser(
        &mut self,
        chat: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<BrowserTabs> {
        if let Some(browser) = self.browser_of(chat.entity_id()) {
            return browser.clone();
        }
        let browser = self.new_browser(chat, window, cx);
        self.browsers.push((chat.entity_id(), browser.clone()));
        browser
    }

    pub(super) fn browser_to_keep(&self, chat: EntityId, cx: &App) -> Option<KeptBrowser> {
        self.browser_of(chat)?.read(cx).to_keep(cx)
    }
}
