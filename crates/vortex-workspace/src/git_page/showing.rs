//! Showing something on the page that was asked for elsewhere: what a turn
//! changed, or one file.

use std::path::PathBuf;

use gpui_kit::{App, Context, Focusable as _, Window};

use super::{GitPage, Whole};

impl GitPage {
    /// Shows `patch`, what a chat's turn changed, until something of the
    /// page is picked.
    pub fn show_turn(&mut self, patch: anyhow::Result<String>, cx: &mut Context<Self>) {
        self.selected = None;
        self.whole = Some(Whole::Turn);
        self.patch = None;
        self.diff_load = None;
        self.show_diff(patch, cx);
        self.reveal_diff(cx);
    }

    /// Shows what changed in the file at `path` in the project; as soon as
    /// git lists it, when it does not yet.
    pub fn show_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.wanted = Some(path);
        if self.show_wanted(cx) {
            self.wanted = None;
        }
    }

    /// Whether the file asked for is listed now, and shown.
    pub(super) fn show_wanted(&mut self, cx: &mut Context<Self>) -> bool {
        let prefix = self.repo.read(cx).status().map(|it| it.prefix().to_owned());
        let wanted = prefix.zip(self.wanted.as_ref());
        let Some(path) = wanted.map(|(prefix, wanted)| prefix.join(wanted)) else {
            return false;
        };
        let mut changes = self.ordered(cx).into_iter();
        let Some(change) = changes.find(|change| change.path == path) else {
            return false;
        };
        self.collapsed.remove(&change.area);
        self.scroll_to(&change, cx);
        self.select(Some(change), cx);
        self.reveal_diff(cx);
        true
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.list_focus.focus(window, cx);
    }

    /// Whether the user's keys go to the page.
    pub fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.list_focus.contains_focused(window, cx)
            || self.message.focus_handle(cx).is_focused(window)
    }
}
