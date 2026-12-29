//! The file tree under the keyboard: one stop for Tab, and what its keys do
//! to the file selected.

use gpui_kit::{Context, KeyDownEvent, Window};

use super::{FilesPage, path_id};
use crate::editor_pane::Keyboard;

impl FilesPage {
    /// Gives the tree the keyboard, on the file it shows as selected.
    pub fn focus_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sides.bring(crate::one_side::Side::List);
        self.tree.update(cx, |tree, cx| {
            if tree.selected_index().is_none() && tree.entry(0).is_some() {
                tree.set_selected_index(Some(0), cx);
            }
            tree.focus(window, cx);
        });
    }

    /// The tree is no stop of its own for Tab. The box around it is, and
    /// passes the keyboard on; it is none while the tree has it, or going
    /// back would end in the tree again.
    pub(super) fn sync_tree_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let within = self.tree_stop.contains_focused(window, cx);
        self.tree_stop = self.tree_stop.clone().tab_stop(!within);
        if self.tree_stop.is_focused(window) {
            cx.defer_in(window, Self::focus_tree);
        }
    }

    pub(super) fn on_tree_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(selected) = self.selected(cx) else {
            return;
        };
        let keystroke = &event.keystroke;
        match keystroke.key.as_str() {
            "enter" if !self.is_folder(&path_id(&selected)) => {
                self.open(&selected, Keyboard::Taken, window, cx);
            }
            "f2" => self.ask_rename(&selected, window, cx),
            "delete" => self.ask_delete(&selected, window, cx),
            "backspace" if keystroke.modifiers.platform => self.ask_delete(&selected, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}
