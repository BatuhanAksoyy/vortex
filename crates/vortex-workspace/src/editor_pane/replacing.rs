//! Taking on a text written elsewhere, as when an agent edits the open
//! file: only what differs changes, so that the cursor stays with its line,
//! the lines in view stay in view and undo goes on working.

use std::ops::Range;

use gpui_kit::{Context, Window, point};
use vortex_git::LineMap;

use super::Document;

impl Document {
    /// Shows `text` in place of what the editor holds.
    pub(super) fn replace_text(&self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            let old = editor.text().to_string();
            let lines = LineMap::new(&old, text);
            let selected = editor.selected_range();
            let reversed = editor.is_selection_reversed();
            let mut scroll = editor.scroll_offset();
            if let (Some(rows), Some(height)) = (editor.visible_row_range(), editor.line_height()) {
                // Rows are lines but for the wrapped ones.
                let moved = height * lines.follow(rows.start) - height * rows.start;
                scroll = point(scroll.x, scroll.y - moved);
            }
            let (range, with) = difference(&old, text);
            editor.set_selected_range(range, cx);
            editor.replace(with.to_owned(), window, cx);
            let follow = |offset| {
                let (line, column) = place(&old, offset);
                offset_of(text, lines.follow(line), column)
            };
            let selected = follow(selected.start)..follow(selected.end);
            editor.set_selected_range_with_direction(selected, reversed, cx);
            editor.set_scroll_offset(scroll, cx);
        });
    }
}

/// The lines of `old` that differ from `new`, first to last, and what is in
/// their place.
fn difference<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
    let same = |pair: &(&str, &str)| pair.0 == pair.1;
    let length = |pair: (&str, &str)| pair.0.len();
    let lines = old.split_inclusive('\n').zip(new.split_inclusive('\n'));
    let start: usize = lines.take_while(same).map(length).sum();
    let (old, new) = (&old[start..], &new[start..]);
    let lines = old.split_inclusive('\n').rev();
    let lines = lines.zip(new.split_inclusive('\n').rev());
    let end: usize = lines.take_while(same).map(length).sum();
    (start..start + old.len() - end, &new[..new.len() - end])
}

/// The line `offset` is in and how far into it.
fn place(text: &str, offset: usize) -> (usize, usize) {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    (line, before.len() - start)
}

/// Where `column` of `line` is, or the line's end when it is shorter.
fn offset_of(text: &str, line: usize, column: usize) -> usize {
    let mut lines = text.split_inclusive('\n');
    let start: usize = lines.by_ref().take(line).map(str::len).sum();
    let line = lines.next().unwrap_or_default();
    let mut column = column.min(line.trim_end_matches(['\r', '\n']).len());
    while !line.is_char_boundary(column) {
        column -= 1;
    }
    start + column
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lines_that_differ_are_replaced() {
        let (range, with) = difference("a\nb\nc\nd\n", "a\nB\nB2\nd\n");
        assert_eq!((range, with), (2..6, "B\nB2\n"));
        assert_eq!(difference("a\n", "x\na\n"), (0..0, "x\n"));
        assert_eq!(difference("a\na\n", "a\n"), (2..4, ""));
        assert_eq!(difference("a", "a\nb"), (0..1, "a\nb"));
    }

    #[test]
    fn a_place_is_found_again_in_a_shorter_line() {
        let text = "one\nşu\n";
        assert_eq!(place(text, 6), (1, 2));
        assert_eq!(offset_of(text, 1, 2), 6);
        assert_eq!(offset_of(text, 1, 1), 4, "not inside a letter");
        assert_eq!(offset_of(text, 0, 9), 3);
        assert_eq!(offset_of(text, 9, 9), text.len());
    }
}
