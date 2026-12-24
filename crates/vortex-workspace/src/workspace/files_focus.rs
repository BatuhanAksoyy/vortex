//! The keyboard given to the Files page: its tree or the file open there.

use gpui_kit::{Context, Window};

use super::Workspace;
use crate::{editor_pane::EditorPane, side_panel::Page};

impl Workspace {
    /// Gives the file tree the keyboard, as the other pages take it: not
    /// when the page only opens for a file, which has it then.
    pub(super) fn focus_tree(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(project) = self.project(cx) {
            let files = project.read(cx).files_page().clone();
            files.update(cx, |files, cx| files.focus_tree(window, cx));
        }
    }

    /// Gives the file open in the editor the keyboard.
    pub fn focus_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::Files, window, cx);
        self.with_editor(window, cx, EditorPane::focus_active);
    }

    /// Has Tab go on from the editor rather than indent, or indent again.
    pub fn toggle_tab_moves_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_editor(window, cx, EditorPane::toggle_tab_moves_on);
    }
}
