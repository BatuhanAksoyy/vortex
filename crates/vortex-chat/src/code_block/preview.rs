//! Which of a box's lines show.

use std::ops::Range;

use super::{CodeLine, MAX_ROWS};
use crate::edit_diff::LineKind;

/// Rows shown of a box not opened, like the reference panel.
const ROWS_IN_VIEW: usize = 8;

/// What a box keeps in view when it does not show all of its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Start,
    /// Where a command that failed says why.
    End,
    /// The lines an edit changes, over those around them.
    Changes,
}

/// The lines of an edit asked about: all, as they are what is decided on.
pub fn asked(lines: &[CodeLine]) -> Range<usize> {
    0..lines.len()
}

/// The lines opened to: all, up to what a chat can take.
pub fn whole(lines: &[CodeLine], keep: Keep) -> Range<usize> {
    let len = lines.len();
    match keep {
        Keep::End => len.saturating_sub(MAX_ROWS)..len,
        Keep::Start | Keep::Changes => 0..len.min(MAX_ROWS),
    }
}

/// The lines shown until the box is opened, which take up a few rows where
/// `columns` characters fit one; all of them when they do.
pub fn preview(lines: &[CodeLine], columns: usize, keep: Keep) -> Range<usize> {
    let rows = |line: &CodeLine| line.text.chars().count().div_ceil(columns.max(1)).max(1);
    let fits = |range: Range<usize>| {
        let mut used = 0;
        let mut fitting = lines[range].iter().take_while(|line| {
            used += rows(line);
            used <= ROWS_IN_VIEW
        });
        fitting.by_ref().count()
    };
    let len = lines.len();
    if fits(0..len) == len {
        return 0..len;
    }
    if keep == Keep::End {
        let mut used = 0;
        let end = lines.iter().rev().take_while(|line| {
            used += rows(line);
            used <= ROWS_IN_VIEW
        });
        return len - end.count().max(1)..len;
    }
    let changed = |line: &CodeLine| line.kind != LineKind::Plain;
    let start = match (
        lines.iter().position(changed),
        lines.iter().rposition(changed),
    ) {
        // As much of what leads up to the change as leaves room for it.
        (Some(first), Some(last)) if keep == Keep::Changes => (0..first)
            .find(|start| start + fits(*start..len) > last)
            .unwrap_or(first),
        _ => 0,
    };
    start..start + fits(start..len).max(1)
}

#[cfg(test)]
mod tests {
    use super::{CodeLine, Keep, LineKind, preview, whole};

    fn lines(kinds: &str) -> Vec<CodeLine> {
        let kind = |c| match c {
            '+' => LineKind::Added,
            '-' => LineKind::Removed,
            _ => LineKind::Plain,
        };
        // `=` is a line three rows long in a box forty characters wide.
        let text = |c| "x".repeat(if c == '=' { 100 } else { 10 });
        kinds
            .chars()
            .map(|c| CodeLine::new(text(c), kind(c)))
            .collect()
    }

    #[test]
    fn a_box_not_opened_counts_the_rows_its_lines_wrap_to() {
        let shown = |kinds: &str, keep| preview(&lines(kinds), 40, keep);
        assert_eq!(shown("........", Keep::Start), 0..8, "all fit");
        assert_eq!(shown(".........", Keep::Start), 0..8);
        assert_eq!(shown("===.", Keep::Start), 0..2, "though only four lines");
        assert_eq!(shown("...........", Keep::End), 3..11);
        let one = [CodeLine::new("x".repeat(4000), LineKind::Plain)];
        assert_eq!(preview(&one, 40, Keep::Start), 0..1, "never none");
    }

    #[test]
    fn an_edit_not_opened_shows_what_it_changes() {
        let shown = |kinds: &str| preview(&lines(kinds), 40, Keep::Changes);
        assert_eq!(shown("...-+..."), 0..8);
        assert_eq!(shown("===-+==="), 1..5, "the lines before it that fit");
        assert_eq!(shown("...-+---++++++++..."), 3..11, "the change alone");
    }

    #[test]
    fn a_box_opened_ends_where_a_failure_does() {
        let many = lines(&".".repeat(500));
        assert_eq!(whole(&many, Keep::Start), 0..200);
        assert_eq!(whole(&many, Keep::End), 300..500);
    }
}
