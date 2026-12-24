//! How an open file differs from the last commit, and that shown in place of
//! its text.

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, SharedString,
    component::diff::{DiffFile, DiffState},
};
use vortex_git::LineChange;

use super::document::{Document, View};

/// Typing is compared with the last commit once it pauses.
const DEBOUNCE: Duration = Duration::from_millis(150);

impl Document {
    pub(super) fn load_base(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.text_path() else {
            return;
        };
        let read = cx.background_spawn(async move { vortex_git::base_text(&path) });
        self.base_load = Some(cx.spawn(async move |this, cx| {
            let base = read.await;
            let _ = this.update(cx, |this, cx| {
                this.base = base.map(SharedString::from);
                this.compare(cx);
            });
        }));
    }

    /// Finds what changed since the last commit.
    pub(super) fn compare(&mut self, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text().clone();
        let base = self.base.clone();
        self.comparing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let find = cx.background_spawn(async move {
                let text = text.to_string();
                let changes = base.map(|base| vortex_git::line_changes(&base, &text));
                (changes.unwrap_or_default(), text)
            });
            let (changes, text) = find.await;
            let _ = this.update(cx, |this, cx| this.show_changes(changes, &text, cx));
        }));
    }

    fn show_changes(&mut self, changes: Vec<LineChange>, text: &str, cx: &mut Context<Self>) {
        self.marks.set(&changes, text, cx);
        self.changed = !changes.is_empty();
        self.minimap
            .update(cx, |minimap, cx| minimap.set_changes(changes, cx));
        if !self.changed && self.shows_changes() {
            self.view = View::Text;
        }
        if let View::Changes(diff) = &self.view {
            let files = self.diff_files(self.base.as_deref().unwrap_or_default(), text);
            diff.update(cx, |diff, cx| diff.set_files(files, cx));
        }
        cx.notify();
    }

    /// Switches between the text and its changes since the last commit.
    pub fn toggle_changes(&mut self, cx: &mut Context<Self>) {
        self.view = if self.changed && !self.shows_changes() {
            let base = self.base.as_deref().unwrap_or_default();
            let files = self.diff_files(base, &self.text(cx).to_string());
            View::Changes(cx.new(|cx| DiffState::new(files, cx)))
        } else {
            View::Text
        };
        cx.notify();
    }

    /// The change from `base` to `text`.
    pub(super) fn diff_files(&self, base: &str, text: &str) -> Vec<DiffFile> {
        let patch = vortex_git::patch(self.title(), base, text);
        DiffFile::parse(&patch).unwrap_or_default()
    }
}
