//! Editing by whole lines and words, which the text box does not do itself:
//! the commands with keys of their own, and what Home, Copy, Cut and a typed
//! bracket do beyond what the box makes of them.

use std::{ops::Range, path::PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    Action, App, ClipboardItem, Context, KeyDownEvent, MouseDownEvent, Stateful, Window,
    component::input::{Copy, Cut, Escape, MoveHome, SelectToStartOfLine},
    div,
};
use vortex_project::{Edit, LineChange};

use super::{EditorPane, document::Document};

impl EditorPane {
    /// Changes the lines the cursor is in or the selection touches.
    pub fn change_lines(
        &mut self,
        change: LineChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.in_text(cx, |document, cx| {
            document.edit_lines(|_| Some(change), window, cx);
        });
    }

    pub fn toggle_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.in_text(cx, |document, cx| {
            let marks = |language: &str| {
                vortex_project::comment_marks(language).map(LineChange::ToggleComment)
            };
            document.edit_lines(marks, window, cx);
        });
    }

    /// Selects the line the cursor is in; again, the one under it too.
    pub fn select_line(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.in_text(cx, |document, cx| {
            let (text, selected) = document.selection(cx);
            let lines = vortex_project::whole_lines(&text, &selected);
            let lines = if lines == selected {
                let next = vortex_project::whole_lines(&text, &(lines.end..lines.end));
                lines.start..next.end
            } else {
                lines
            };
            document.select(lines, cx);
        });
    }

    /// Selects the word at the cursor; again, the next place that reads the
    /// same as well, to edit them all at once.
    pub fn select_next_same(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.in_text(cx, |document, cx| {
            let (text, selected) = document.selection(cx);
            let word = vortex_project::word_at(&text, selected.start);
            if let Some(word) = word.filter(|_| selected.is_empty()) {
                document.select(word, cx);
            } else if let Some(next) = vortex_project::next_same(&text, &selected) {
                document.cursors.several = true;
                document
                    .editor
                    .update(cx, |editor, cx| editor.add_selection(next, cx));
            }
        });
    }

    /// The file shown, with the first and last line selected in it, from 1,
    /// and what they say.
    pub fn selected_lines(&self, cx: &App) -> Option<(PathBuf, [usize; 2], String)> {
        let document = self.active_document()?.read(cx);
        let path = document.path()?.to_path_buf();
        let (text, selected) = document.selection(cx);
        if selected.is_empty() {
            return None;
        }
        let lines = vortex_project::whole_lines(&text, &selected);
        let first = text[..lines.start].matches('\n').count() + 1;
        let text = text[lines].to_owned();
        let last = first + text.lines().count().saturating_sub(1);
        Some((path, [first, last], text))
    }

    /// Runs `act` on the file shown, unless it is not text to edit.
    fn in_text(
        &self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Document, &mut Context<Document>),
    ) {
        let Some(document) = self.active_document() else {
            return;
        };
        document.update(cx, |document, cx| {
            if document.is_edited_as_text() {
                act(document, cx);
            }
        });
    }
}

/// What is known of the text box's cursors.
#[derive(Default)]
pub(super) struct Cursors {
    /// There may be more than one. The box does not say how many, and what
    /// is done here moves one, so then its own keys are left to it.
    several: bool,
}

impl Document {
    /// A key ran `action` in the text box.
    pub(super) fn ran(&mut self, action: &dyn Action) {
        // Not exported, so told by their names.
        if matches!(
            action.name(),
            "input::AddCursorAbove" | "input::AddCursorBelow"
        ) {
            self.cursors.several = true;
        }
    }

    /// Whether its text shows and may be changed.
    pub(super) fn is_edited_as_text(&self) -> bool {
        self.shows_text() && self.text_path().is_some()
    }

    fn selection(&self, cx: &App) -> (String, Range<usize>) {
        let editor = self.editor.read(cx);
        (editor.text().to_string(), editor.selected_range())
    }

    fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.cursors.several = false;
        self.editor
            .update(cx, |editor, cx| editor.set_selected_range(range, cx));
    }

    /// Makes `edit` one step to undo.
    fn edit(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        self.cursors.several = false;
        self.editor.update(cx, |editor, cx| {
            editor.set_selected_range(edit.range, cx);
            editor.replace(edit.text, window, cx);
            editor.set_selected_range(edit.selected, cx);
        });
    }

    fn edit_lines(
        &mut self,
        change: impl Fn(&str) -> Option<LineChange>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (text, selected) = self.selection(cx);
        let edit = change(self.language())
            .and_then(|change| vortex_project::change_lines(&text, &selected, change));
        if let Some(edit) = edit {
            self.edit(edit, window, cx);
        }
    }

    /// Goes to the first letter of the line, and from there to its start;
    /// `false` leaves it to the text box.
    fn go_home(&mut self, extend: bool, cx: &mut Context<Self>) -> bool {
        if self.cursors.several {
            return false;
        }
        let (text, selected) = self.selection(cx);
        let editor = self.editor.read(cx);
        let (cursor, reversed) = (editor.cursor(), editor.is_selection_reversed());
        let to = vortex_project::line_home(&text, cursor);
        let from = match (extend, reversed) {
            (false, _) => to,
            (true, true) => selected.end,
            (true, false) => selected.start,
        };
        self.editor.update(cx, |editor, cx| {
            let range = from.min(to)..from.max(to);
            editor.set_selected_range_with_direction(range, to < from, cx);
        });
        true
    }

    /// Copies the line the cursor is in when nothing is selected; `false`
    /// leaves it to the text box.
    fn copy_line(&mut self, cut: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (text, selected) = self.selection(cx);
        if self.cursors.several || !selected.is_empty() {
            return false;
        }
        let lines = vortex_project::whole_lines(&text, &selected);
        cx.write_to_clipboard(ClipboardItem::new_string(text[lines.clone()].to_owned()));
        if cut && self.is_edited_as_text() {
            let at = lines.start;
            let edit = Edit {
                range: lines,
                text: String::new(),
                selected: at..at,
            };
            self.edit(edit, window, cx);
        }
        true
    }

    /// Puts what is selected between the brackets or quotes typed.
    fn surround(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(typed) = event.keystroke.key_char.as_deref() else {
            return;
        };
        if self.cursors.several || !self.is_edited_as_text() {
            return;
        }
        let selected = self.editor.read(cx).selected_range();
        if selected.is_empty() {
            return;
        }
        let (text, _) = self.selection(cx);
        if let Some(edit) = vortex_project::surround(&text, &selected, typed) {
            self.edit(edit, window, cx);
            cx.stop_propagation();
        }
    }

    /// The box around the text, which has its keys first.
    pub(super) fn with_line_keys(cx: &Context<Self>) -> Stateful<gpui_kit::Div> {
        let taken = |taken: bool, cx: &mut Context<Self>| {
            if taken {
                cx.stop_propagation();
            } else {
                cx.propagate();
            }
        };
        div()
            .id("editor-text")
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                this.cursors.several = event.modifiers.alt;
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, _| {
                this.cursors.several = false;
            }))
            .capture_action(cx.listener(move |this, _: &MoveHome, _, cx| {
                let done = this.go_home(false, cx);
                taken(done, cx);
            }))
            .capture_action(cx.listener(move |this, _: &SelectToStartOfLine, _, cx| {
                let done = this.go_home(true, cx);
                taken(done, cx);
            }))
            .capture_action(cx.listener(move |this, _: &Copy, window, cx| {
                let done = this.copy_line(false, window, cx);
                taken(done, cx);
            }))
            .capture_action(cx.listener(move |this, _: &Cut, window, cx| {
                let done = this.copy_line(true, window, cx);
                taken(done, cx);
            }))
            .capture_key_down(cx.listener(Self::surround))
    }
}
