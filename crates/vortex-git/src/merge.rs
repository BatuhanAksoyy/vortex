//! Bringing two changes to one text together, and finding where git left that
//! to the user.

use std::{ops::Range, time::Duration};

use similar::{ChangeTag, TextDiff};

/// Past this the diff gets coarser, and so finds more in conflict.
const TIME_LIMIT: Duration = Duration::from_millis(500);

/// One change to the base text: the lines it takes out and what it puts in
/// their place.
#[derive(PartialEq, Eq)]
struct Edit {
    lines: Range<usize>,
    text: String,
}

/// `base` with both the changes made to it in `mine` and those in `theirs`;
/// `None` when they changed the same lines, or lines next to each other.
#[must_use]
pub fn merge_texts(base: &str, mine: &str, theirs: &str) -> Option<String> {
    let mut edits = edits(base, mine);
    for edit in self::edits(base, theirs) {
        if !edits.contains(&edit) {
            edits.push(edit);
        }
    }
    edits.sort_by_key(|edit| edit.lines.start);
    if edits
        .windows(2)
        .any(|pair| pair[0].lines.end >= pair[1].lines.start)
    {
        return None;
    }
    let mut merged = String::new();
    let mut left = base.split_inclusive('\n');
    let mut at = 0;
    for edit in edits {
        merged.extend(left.by_ref().take(edit.lines.start - at));
        merged.push_str(&edit.text);
        left.by_ref().take(edit.lines.len()).for_each(drop);
        at = edit.lines.end;
    }
    merged.extend(left);
    Some(merged)
}

fn edits(base: &str, text: &str) -> Vec<Edit> {
    let diff = TextDiff::configure()
        .timeout(TIME_LIMIT)
        .diff_lines(base, text);
    let changed = diff
        .ops()
        .iter()
        .filter(|op| op.tag() != similar::DiffTag::Equal);
    changed
        .map(|op| Edit {
            lines: op.old_range(),
            text: diff
                .iter_changes(op)
                .filter(|change| change.tag() == ChangeTag::Insert)
                .map(|change| change.value())
                .collect(),
        })
        .collect()
}

/// How many conflicts git marked in `text` that are still there.
#[must_use]
pub fn conflict_markers(text: &str) -> usize {
    let starts = text.lines().filter(|line| line.starts_with("<<<<<<< "));
    starts.count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "one\ntwo\nthree\nfour\nfive\n";

    #[test]
    fn changes_to_different_lines_are_both_kept() {
        let mine = "zero\none\ntwo\nthree\nfour\nfive\n";
        let theirs = "one\ntwo\nthree\nFOUR\nfive\nsix\n";
        assert_eq!(
            merge_texts(BASE, mine, theirs).unwrap(),
            "zero\none\ntwo\nthree\nFOUR\nfive\nsix\n"
        );
        assert_eq!(merge_texts(BASE, mine, BASE).unwrap(), mine);
        assert_eq!(
            merge_texts(BASE, mine, mine).unwrap(),
            mine,
            "the same change"
        );
    }

    #[test]
    fn a_line_both_changed_is_left_to_the_user() {
        let mine = BASE.replace("two", "2");
        assert_eq!(merge_texts(BASE, &mine, &BASE.replace("two", "II")), None);
        assert_eq!(merge_texts(BASE, &mine, &BASE.replace("three", "3")), None);
        let end = |line: &str| format!("{BASE}{line}\n");
        assert_eq!(merge_texts(BASE, &end("mine"), &end("theirs")), None);
    }

    #[test]
    fn markers_are_counted_by_where_conflicts_start() {
        let text = "a\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> work\n";
        assert_eq!(conflict_markers(text), 1);
        assert_eq!(conflict_markers("a << b\n=======\n"), 0);
    }
}
