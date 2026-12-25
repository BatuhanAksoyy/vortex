//! The browser out of its place beside the chats: filling the window's work
//! area, or moved to a window of its own, as a browser.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Context, Entity, EntityId, FontWeight, Window, WindowBounds,
    WindowOptions,
    component::{ActiveTheme as _, TitleBar, v_flex},
    div, px, size,
};

use gpui_kit::WeakEntity;

use super::{Workspace, browser_shown::BrowserShown};
use crate::{
    browser::{BrowserFrame, BrowserTabs},
    chat_panel::tab_title,
    commands::CloseEditor,
};

#[derive(Default)]
pub(super) struct BrowserWindows {
    /// Whose browser the panel shows.
    pub(super) shown: BrowserShown,
    /// Whether the browser fills the work area; not kept across restarts.
    maximized: bool,
    /// The windows browsers were moved to, by their tabs.
    detached: Vec<(EntityId, AnyWindowHandle)>,
}

impl BrowserWindows {
    fn window_of(&self, tabs: EntityId) -> Option<AnyWindowHandle> {
        let mut detached = self.detached.iter();
        detached.find_map(|(id, window)| (*id == tabs).then_some(*window))
    }

    pub(super) fn close_all(&mut self, cx: &mut App) {
        for (_, window) in self.detached.drain(..) {
            // Already gone when it is what closes this one.
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    }
}

/// Takes the tabs `id` back to the `owner` window once theirs closes.
fn reattach_on_close(
    window: &mut Window,
    owner: (AnyWindowHandle, WeakEntity<Workspace>),
    id: EntityId,
    cx: &mut App,
) {
    window.on_window_should_close(cx, move |_, cx| {
        let (home, workspace) = owner.clone();
        // Deferred: this window is in use until it has answered.
        cx.defer(move |cx| {
            let reattach = |window: &mut Window, cx: &mut App| {
                workspace.update(cx, |this, cx| this.reattach_browser(id, window, cx))
            };
            let _ = home.update(cx, |_, window, cx| reattach(window, cx));
        });
        true
    });
}

/// What the browser's own window shows.
struct DetachedBrowser {
    tabs: Entity<BrowserTabs>,
    title: String,
}

impl Render for DetachedBrowser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            // Else it would close a file in the window behind.
            .on_action(cx.listener(|this, _: &CloseEditor, window, cx| {
                this.tabs.update(cx, |tabs, cx| tabs.close_open(window, cx));
            }))
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                TitleBar::new().child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.title.clone()),
                ),
            )
            .child(div().flex_1().min_h_0().child(self.tabs.clone()))
    }
}

impl Workspace {
    /// The browser to draw over the whole work area, if it fills it.
    pub(super) fn maximized_browser(&self, cx: &App) -> Option<Entity<BrowserTabs>> {
        let maximized = self.browser_windows.maximized;
        self.browser(cx).filter(|_| maximized).cloned()
    }

    pub(super) fn set_browser_maximized(&mut self, maximized: bool, cx: &mut Context<Self>) {
        if self.browser_windows.maximized == maximized {
            return;
        }
        self.browser_windows.maximized = maximized;
        let frame = if maximized {
            BrowserFrame::Maximized
        } else {
            BrowserFrame::Docked
        };
        for (_, tabs) in &self.browsers {
            if !tabs.read(cx).is_detached() {
                tabs.update(cx, |tabs, cx| tabs.set_frame(frame, cx));
            }
        }
        cx.notify();
    }

    pub(super) fn toggle_browser_maximized(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let maximized = !self.browser_windows.maximized;
        if maximized {
            // The two would cover each other.
            self.uncover_chats(cx);
        }
        self.set_browser_maximized(maximized, cx);
        self.focus_browser(window, cx);
    }

    /// Moves `tabs` to a window of their own, their pages as they are.
    pub(super) fn detach_browser(
        &mut self,
        tabs: &Entity<BrowserTabs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.browser_windows.window_of(tabs.entity_id()).is_some() {
            return;
        }
        self.set_browser_maximized(false, cx);
        let title = self.chat_of_browser(tabs).map_or_else(
            || "Browser".to_owned(),
            |panel| {
                let panel = panel.read(cx);
                let session = tab_title(panel.chat().read(cx).title());
                let project = panel.project().read(cx).name();
                format!("{session} · {project} · Browser")
            },
        );
        let owner = (window.window_handle(), cx.entity().downgrade());
        let moved = tabs.clone();
        let bounds = Bounds::centered(None, size(px(1280.), px(860.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(480.), px(360.))),
            ..TitleBar::window_options()
        };
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            window.set_window_title(&title);
            let id = moved.entity_id();
            reattach_on_close(window, owner, id, cx);
            moved.update(cx, |tabs, cx| {
                tabs.set_frame(BrowserFrame::Detached, cx);
                tabs.rehome(window, cx);
                tabs.set_shown(true, window, cx);
                tabs.focus_content(window, cx);
            });
            cx.new(|_| DetachedBrowser { tabs: moved, title })
        });
        match opened {
            Ok((handle, _)) => {
                let detached = &mut self.browser_windows.detached;
                detached.push((tabs.entity_id(), handle));
                self.focus_active_chat(window, cx);
                cx.notify();
            }
            Err(error) => log::error!("cannot open the browser's window: {error:#}"),
        }
    }

    /// Brings the active chat's browser window forward, if it has one.
    pub(super) fn front_detached_browser(&self, cx: &mut Context<Self>) -> bool {
        let tabs = self.own_browser().map(Entity::entity_id);
        let Some(window) = tabs.and_then(|tabs| self.browser_windows.window_of(tabs)) else {
            return false;
        };
        let _ = window.update(cx, |_, window, _| window.activate_window());
        true
    }

    /// Takes the tabs back beside their chat, their window closing.
    fn reattach_browser(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        self.browser_windows
            .detached
            .retain(|(tabs, _)| *tabs != id);
        let tabs = self
            .browsers
            .iter()
            .find(|(_, tabs)| tabs.entity_id() == id);
        if let Some((_, tabs)) = tabs {
            tabs.clone().update(cx, |tabs, cx| {
                tabs.set_frame(BrowserFrame::Docked, cx);
                tabs.rehome(window, cx);
                tabs.set_shown(false, window, cx);
            });
        }
        self.sync_aside(window, cx);
    }

    pub(super) fn close_browser_window(
        &mut self,
        id: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(own) = self.browser_windows.window_of(id) {
            let _ = own.update(cx, |_, window, _| window.remove_window());
            self.reattach_browser(id, window, cx);
        }
    }

    /// Closes the window of a chat that closes.
    pub(super) fn drop_browser_window(&mut self, chat: EntityId, cx: &mut Context<Self>) {
        let tabs = self.browsers.iter().find(|(id, _)| *id == chat);
        let Some(id) = tabs.map(|(_, tabs)| tabs.entity_id()) else {
            return;
        };
        if let Some(own) = self.browser_windows.window_of(id) {
            let _ = own.update(cx, |_, window, _| window.remove_window());
            self.browser_windows
                .detached
                .retain(|(tabs, _)| *tabs != id);
        }
    }
}
