//! What of a session's browser is there again at the next start: the
//! address of each tab. Only the one in front loads, once it is seen.

use gpui_kit::{App, Context, Window};
use serde::{Deserialize, Serialize};

use super::BrowserTabs;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptBrowser {
    pub tabs: Vec<String>,
    pub active: usize,
}

impl BrowserTabs {
    /// `None` when no tab has a page.
    pub fn to_keep(&self, cx: &App) -> Option<KeptBrowser> {
        let mut kept = KeptBrowser::default();
        for (at, tab) in self.tabs.iter().enumerate() {
            let url = tab.browser.read(cx).url();
            if url.is_empty() {
                continue;
            }
            if at == self.active {
                kept.active = kept.tabs.len();
            }
            kept.tabs.push(url.to_owned());
        }
        (!kept.tabs.is_empty()).then_some(kept)
    }

    /// Has the tabs of `kept` in place of the empty one it starts with.
    pub fn restore(&mut self, kept: KeptBrowser, window: &mut Window, cx: &mut Context<Self>) {
        if kept.tabs.is_empty() {
            return;
        }
        self.tabs.clear();
        self.next = 1;
        for url in kept.tabs {
            let browser = self.open(window, cx);
            browser.update(cx, |browser, cx| browser.rest_at(url, window, cx));
        }
        self.select(kept.active, window, cx);
    }
}
