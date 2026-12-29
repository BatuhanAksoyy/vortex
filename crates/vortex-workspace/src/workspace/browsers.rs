//! The panel beside or under the chats: the active session's browser or
//! terminal.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, TestSupportExt, Window,
    assets::IconName as Lucide,
    base::Selectable as _,
    component::{
        ActiveTheme,
        badge::Badge,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div,
};
use vortex_chat::scale::ScaledButton as _;

use super::{Workspace, chats};
use vortex_settings::BrowserPlace;

use crate::{
    browser::{BrowserEvent, BrowserTabs},
    chat_panel::ChatPanel,
    commands::{ToggleBrowser, ToggleTerminal},
    config,
    side_panel::Aside,
};

impl Workspace {
    /// Follows the active session to its browser while the panel is open.
    pub(super) fn sync_aside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_browser(window, cx);
        self.sync_terminal(window, cx);
    }

    pub(super) fn new_browser(
        &self,
        chat: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<BrowserTabs> {
        let profile = self.data_dir.as_ref().map(|dir| dir.join("browser"));
        let session = chat.read(cx).chat().clone();
        let browser = cx.new(|cx| {
            let mut tabs = BrowserTabs::new(profile, window, cx);
            tabs.belong_to(&session, cx);
            tabs
        });
        let events = cx.subscribe_in(&browser, window, Self::on_browser);
        events.detach();
        let asked_in = chat.downgrade();
        // The chat tells a phone what the browser waits on, which the panel
        // alone shows on the desktop.
        cx.observe(&browser, move |_, tabs, cx| {
            let site = tabs.read(cx).waiting_site(cx);
            let Some(panel) = asked_in.upgrade() else {
                return;
            };
            let chat = panel.read(cx).chat().clone();
            chat.update(cx, |chat, cx| chat.set_site_ask(site, cx));
        })
        .detach();
        browser
    }

    fn on_browser(
        &mut self,
        tabs: &Entity<BrowserTabs>,
        event: &BrowserEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            BrowserEvent::Close if tabs.read(cx).is_detached() => {
                self.close_browser_window(tabs.entity_id(), window, cx);
            }
            BrowserEvent::Close => self.toggle_browser(window, cx),
            BrowserEvent::Maximize => self.toggle_browser_maximized(window, cx),
            BrowserEvent::Detach => self.detach_browser(tabs, window, cx),
            BrowserEvent::Pin => self.toggle_browser_pin(tabs, window, cx),
            BrowserEvent::Own => self.show_own_browser(window, cx),
            BrowserEvent::Moved => {
                self.sync_browser(window, cx);
                self.save_layout(cx);
            }
            BrowserEvent::Attach(attachments) => {
                let Some(panel) = self.chat_of_browser(tabs) else {
                    return;
                };
                let chat = panel.read(cx).chat().clone();
                chat.update(cx, |chat, cx| chat.attach(attachments.clone(), cx));
                window.activate_window();
                chats::focus(&chat, window, cx);
            }
        }
    }

    /// Answers the question about a site the chat's browser asks.
    pub(super) fn answer_site(
        &mut self,
        panel: &Entity<ChatPanel>,
        allow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = panel.entity_id();
        if let Some(tabs) = self.browser_of(id).cloned() {
            tabs.update(cx, |tabs, cx| tabs.decide_site(allow, window, cx));
        }
    }

    pub fn toggle_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.project(cx).is_none() {
            Self::needs_project(window, cx);
            return;
        }
        if self.front_detached_browser(cx) {
            return;
        }
        // Open with nothing to show, it is not there to the user.
        let open = self.browser(cx).is_none();
        self.side_panel.set_open(Aside::Browser, open);
        if open {
            self.ask_for_browser();
        }
        // Opened while the side panel fills the window, it would not show.
        self.uncover_chats(cx);
        self.save_side_panel(cx);
        self.sync_aside(window, cx);
        if open {
            self.focus_browser(window, cx);
        } else {
            self.focus_active_chat(window, cx);
        }
    }

    /// Shows `url` in the active session's browser.
    pub(super) fn open_page(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.front_detached_browser(cx) {
            self.side_panel.set_open(Aside::Browser, true);
            self.uncover_chats(cx);
            self.save_side_panel(cx);
            self.show_own_browser(window, cx);
        }
        if let Some(browser) = self.own_browser().cloned() {
            browser.update(cx, |tabs, cx| tabs.show_page(url, window, cx));
        }
    }

    pub(super) fn focus_browser(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(browser) = self.browser(cx).cloned() {
            browser.update(cx, |tabs, cx| tabs.focus_content(window, cx));
        }
    }

    /// The terminal's button, with a dot while the agent did something there
    /// the user has not seen.
    fn terminal_toggle(
        &self,
        shown: bool,
        slot: Slot,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let unseen = !shown
            && self
                .terminal()
                .is_some_and(|tabs| tabs.read(cx).is_unseen());
        let tooltip = match (shown, unseen) {
            (true, _) => "Hide terminal",
            (false, true) => "Show terminal: the agent used it",
            (false, false) => "Show terminal",
        };
        let button = slot
            .button(Button::new("toggle-terminal"), Lucide::SquareTerminal)
            .selected(shown)
            .tooltip_with_action(tooltip, &ToggleTerminal, None)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_terminal(window, cx)));
        let dot = cx.theme().primary;
        div()
            .id("terminal-toggle")
            .test_support()
            .aria_label(if unseen {
                "Terminal, used by the agent"
            } else {
                "Terminal"
            })
            .map(|toggle| {
                if unseen {
                    toggle.child(Badge::new().dot().color(dot).child(button))
                } else {
                    toggle.child(button)
                }
            })
    }

    fn browser_toggle(shown: bool, slot: Slot, cx: &Context<Self>) -> impl IntoElement {
        slot.button(Button::new("toggle-browser"), Lucide::Globe)
            .selected(shown)
            .tooltip_with_action(
                if shown {
                    "Hide browser"
                } else {
                    "Show browser"
                },
                &ToggleBrowser,
                None,
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_browser(window, cx)))
    }

    /// Which bar the toggle of the panel that opens at `place` is in: beside
    /// the chats on the side it opens, and for the bottom in the status bar
    /// under the chats, or in the title bar when that is hidden.
    fn slot(&self, place: BrowserPlace, cx: &App) -> Slot {
        match place {
            BrowserPlace::Left => Slot::TitleLeft,
            BrowserPlace::Bottom
                if config::window_settings(self.shown_root.as_deref(), cx)
                    .layout
                    .status_bar =>
            {
                Slot::Status
            }
            BrowserPlace::Right | BrowserPlace::Bottom => Slot::TitleRight,
        }
    }

    /// The browser's and the terminal's buttons that belong in `slot`.
    pub(super) fn render_aside_toggles(
        &self,
        slot: Slot,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        self.project(cx)?;
        let layout = &config::window_settings(self.shown_root.as_deref(), cx).layout;
        if !layout.title_bar_buttons {
            return None;
        }
        let browser = (self.slot(layout.browser, cx) == slot)
            .then(|| Self::browser_toggle(self.browser(cx).is_some(), slot, cx));
        let terminal = (self.slot(layout.terminal, cx) == slot)
            .then(|| self.terminal_toggle(self.side_panel.is_open(Aside::Terminal), slot, cx));
        if browser.is_none() && terminal.is_none() {
            return None;
        }
        Some(h_flex().gap_1().children(browser).children(terminal))
    }
}

/// Where a toggle is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    TitleLeft,
    TitleRight,
    Status,
}

impl Slot {
    /// `button` with `icon`, sized for the bar.
    fn button(self, button: Button, icon: Lucide) -> Button {
        let button = button.ghost();
        match self {
            Self::Status => button.row_icon(icon),
            Self::TitleLeft | Self::TitleRight => button.control_icon(icon),
        }
    }
}
