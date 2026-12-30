//! Tabs for the windows pages open: beside the page's own, and gone when
//! the page closes them.

use gpui_kit::{Context, Focusable as _, Window};

use super::{BrowserTabs, PageWindow};

impl BrowserTabs {
    pub(super) fn on_page_window(
        &mut self,
        number: u32,
        event: &PageWindow,
        cx: &mut Context<Self>,
    ) {
        let act = match event {
            PageWindow::Opened => Self::show_window,
            PageWindow::Closed => Self::close,
        };
        // A tab is made in the window the tabs live in, which may be the one
        // this is told from.
        let (home, tabs) = (self.home, cx.weak_entity());
        cx.defer(move |cx| {
            let _ = home.update(cx, |_, window, cx| {
                tabs.update(cx, |tabs, cx| act(tabs, number, window, cx))
            });
        });
    }

    /// Shows the window the page in tab `number` opened. The user and the
    /// agent go along when they are at that page.
    fn show_window(&mut self, number: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.position(number) else {
            return;
        };
        let opener = self.tabs[at].browser.clone();
        let Some(connected) = opener.update(cx, |browser, _| browser.take_window()) else {
            return;
        };
        let focused = opener.focus_handle(cx).contains_focused(window, cx);
        let seen = at == self.active;
        let browser = self.insert(at + 1, Some(number), window, cx);
        browser.update(cx, |browser, cx| browser.adopt(connected, window, cx));
        if self.agent_tab == Some(number) {
            self.agent_tab = Some(self.tabs[at + 1].number);
        }
        if seen {
            self.select(at + 1, window, cx);
        }
        if seen && focused {
            self.focus_content(window, cx);
        }
        cx.notify();
    }
}
