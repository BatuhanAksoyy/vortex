//! Where the tabs are shown: beside the chats, filling the window's work
//! area, or in a window of their own, which their browsers then live in.

use gpui_kit::prelude::*;
use gpui_kit::{AsyncApp, Context, WeakEntity, Window};

use super::Browser;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Frame {
    #[default]
    Docked,
    Maximized,
    Detached,
}

/// Updates `browser` in the window it lives in, which may have changed since
/// the task asking was started.
pub(super) fn at_home<R>(
    browser: &WeakEntity<Browser>,
    cx: &mut AsyncApp,
    update: impl FnOnce(&mut Browser, &mut Window, &mut Context<Browser>) -> R,
) -> anyhow::Result<R> {
    let home = browser.read_with(cx, |browser, _| browser.home)?;
    cx.update_window(home, |_, window, cx| {
        browser.update(cx, |browser, cx| update(browser, window, cx))
    })?
}

impl Browser {
    /// Moves to `window`. The page stays as it is; only what is bound to a
    /// window is made anew.
    pub(super) fn rehome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.home == window.window_handle() {
            return;
        }
        self.home = window.window_handle();
        let typed = self.address.read(cx).value();
        let (address, enter) = Self::address_field(window, cx);
        address.update(cx, |address, cx| address.set_value(typed, window, cx));
        self.address = address;
        self.address_events = enter;
        cx.notify();
    }
}
