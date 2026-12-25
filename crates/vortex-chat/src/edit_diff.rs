//! The lines an Edit, `MultiEdit` or Write call changes, read from its input,
//! so they can be shown before the tool has run. An edit's input repeats
//! lines around the change to say where it is; those stay unmarked, and the
//! ones far from any change are left out, as in `git diff`.

use std::time::Duration;

use serde_json::Value;
use similar::{ChangeTag, TextDiff};
use vortex_agent::Hunk;

use crate::tool_format::plural;

/// Unchanged lines kept on each side of a change.
const CONTEXT: usize = 3;
/// A large edit past it is told less exactly rather than hold up a frame.
const TIME_LIMIT: Duration = Duration::from_millis(50);
/// Stands for the unchanged lines left out.
pub const GAP: &str = "⋯";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Plain,
    Added,
    Removed,
}

/// Whether a change was made, or is only about to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tense {
    Done,
    ToDo,
}

impl Tense {
    fn pick(self, done: &'static str, to_do: &'static str) -> &'static str {
        match self {
            Self::Done => done,
            Self::ToDo => to_do,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct EditDiff {
    pub lines: Vec<(LineKind, String)>,
    pub extent: Extent,
}

/// How much of the file a change's lines are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Extent {
    /// Those that change, and some around them.
    #[default]
    Parts,
    /// The whole file as it is written.
    Written,
    /// The whole file, which goes.
    Deleted,
}

/// Whether `tool` changes files by lines that [`EditDiff::of`] can read.
pub fn is_edit(tool: &str) -> bool {
    matches!(tool, "Edit" | "MultiEdit" | "Write" | "Delete")
}

impl EditDiff {
    /// The change `call` makes; `None` for a tool that changes no file.
    pub fn of(tool: &str, input: &Value) -> Option<Self> {
        let mut diff = Self::default();
        match tool {
            "Edit" if input.get("patch").is_some() => diff.push_patch(text(input.get("patch"))),
            "Edit" => diff.push_edit(input),
            "MultiEdit" => input
                .get("edits")?
                .as_array()?
                .iter()
                .for_each(|edit| diff.push_edit(edit)),
            "Write" => {
                diff.push_file(LineKind::Added, input);
                diff.extent = Extent::Written;
            }
            "Delete" => {
                diff.push_file(LineKind::Removed, input);
                diff.extent = Extent::Deleted;
            }
            _ => return None,
        }
        Some(diff)
    }

    /// A whole file's lines are numbered from 1.
    pub fn numbered(&self) -> bool {
        self.extent != Extent::Parts
    }

    fn push_file(&mut self, kind: LineKind, input: &Value) {
        let lines = text(input.get("content")).lines();
        self.lines = lines.map(|line| (kind, line.into())).collect();
    }

    /// The lines of a unified diff, which says itself where they stand.
    fn push_patch(&mut self, patch: &str) {
        for line in patch.lines() {
            let (kind, text) = match line.split_at_checked(1) {
                Some(("@", _)) if self.lines.is_empty() => continue,
                Some(("@", _)) => (LineKind::Plain, GAP),
                Some(("+", text)) => (LineKind::Added, text),
                Some(("-", text)) => (LineKind::Removed, text),
                Some((" ", text)) => (LineKind::Plain, text),
                _ => (LineKind::Plain, line),
            };
            self.lines.push((kind, text.to_owned()));
        }
    }

    fn push_edit(&mut self, edit: &Value) {
        let old: Vec<&str> = text(edit.get("old_string")).lines().collect();
        let new: Vec<&str> = text(edit.get("new_string")).lines().collect();
        let diff = TextDiff::configure()
            .timeout(TIME_LIMIT)
            .diff_slices(&old, &new);
        for group in diff.grouped_ops(CONTEXT) {
            if !self.lines.is_empty() {
                self.lines.push((LineKind::Plain, GAP.into()));
            }
            let changes = group.iter().flat_map(|op| diff.iter_changes(op));
            self.lines.extend(changes.map(|change| {
                let kind = match change.tag() {
                    ChangeTag::Equal => LineKind::Plain,
                    ChangeTag::Insert => LineKind::Added,
                    ChangeTag::Delete => LineKind::Removed,
                };
                (kind, change.value().to_owned())
            }));
        }
    }

    pub fn summary(&self, tense: Tense) -> String {
        let count = |kind| self.lines.iter().filter(|line| line.0 == kind).count();
        let (added, removed) = (count(LineKind::Added), count(LineKind::Removed));
        match self.extent {
            Extent::Parts => changed(added, removed, tense),
            Extent::Written => {
                let verb = tense.pick("Wrote", "Writes");
                format!("{verb} {}", plural(added, "line"))
            }
            Extent::Deleted => {
                let verb = tense.pick("Deleted", "Deletes");
                format!("{verb} {}", plural(removed, "line"))
            }
        }
    }

    /// The lines, each marked as in a diff, cut to about `limit` characters;
    /// `None` when there are none.
    pub fn marked(&self, limit: usize) -> Option<String> {
        let marked = self.lines.iter().map(|(kind, line)| match kind {
            LineKind::Plain => format!(" {line}"),
            LineKind::Added => format!("+{line}"),
            LineKind::Removed => format!("-{line}"),
        });
        fitting(marked, limit)
    }
}

/// The lines of a patch, marked and cut as [`EditDiff::marked`] has them.
pub fn marked_patch(patch: &[Hunk], limit: usize) -> Option<String> {
    let lines = patch.iter().flat_map(|hunk| hunk.lines.iter().cloned());
    fitting(lines, limit)
}

const LEFT_OUT: &str = ", not shown here";

/// Whether `marked` lines end before the edit does.
pub fn is_cut(marked: &str) -> bool {
    marked.ends_with(LEFT_OUT)
}

fn fitting(mut lines: impl Iterator<Item = String>, limit: usize) -> Option<String> {
    let mut size = 0;
    let mut shown = Vec::new();
    while let Some(line) = lines.next() {
        size += line.len();
        if size > limit {
            let left = plural(lines.count() + 1, "more line");
            shown.push(format!("… {left}{LEFT_OUT}"));
            break;
        }
        shown.push(line);
    }
    (!shown.is_empty()).then(|| shown.join("\n"))
}

/// What the tool reported it changed, which also counts what stood in a file
/// that a Write replaced.
pub fn patch_summary(patch: &[Hunk]) -> String {
    let lines = || patch.iter().flat_map(|hunk| &hunk.lines);
    let count = |sign| lines().filter(|line| line.starts_with(sign)).count();
    changed(count('+'), count('-'), Tense::Done)
}

fn changed(added: usize, removed: usize, tense: Tense) -> String {
    let adds = format!("{} {}", tense.pick("Added", "Adds"), plural(added, "line"));
    let removed_lines = plural(removed, "line");
    match (added, removed) {
        (_, 0) => adds,
        (0, _) => format!("{} {removed_lines}", tense.pick("Removed", "Removes")),
        _ => format!(
            "{adds}, {} {removed_lines}",
            tense.pick("removed", "removes")
        ),
    }
}

fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn edit(old: &str, new: &str) -> EditDiff {
        let input = json!({ "old_string": old, "new_string": new });
        EditDiff::of("Edit", &input).unwrap()
    }

    #[test]
    fn only_the_lines_that_differ_count() {
        let one = edit("for x {\n  a();\n}\n", "for x {\n  a();\n  b();\n}\n");
        assert_eq!(one.summary(Tense::Done), "Added 1 line");
        assert_eq!(
            one.marked(200).unwrap(),
            " for x {\n   a();\n+  b();\n }",
            "the lines around it say where"
        );
        assert_eq!(
            edit("a\nb", "c").summary(Tense::Done),
            "Added 1 line, removed 2 lines"
        );
        assert_eq!(edit("a\nb", "a").summary(Tense::Done), "Removed 1 line");
    }

    #[test]
    fn unchanged_lines_far_from_a_change_are_left_out() {
        let same = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let far = edit(&format!("{same}old\n"), &format!("{same}new\n"));
        assert_eq!(far.marked(200).unwrap(), " 7\n 8\n 9\n-old\n+new");
        let ends = edit(&format!("a\n{same}old\n"), &format!("b\n{same}new\n"));
        let gaps = ends.lines.iter().filter(|(_, line)| line == GAP).count();
        assert_eq!(gaps, 1);
    }

    #[test]
    fn multi_edit_and_write_are_covered() {
        let multi = json!({ "edits": [
            { "old_string": "x", "new_string": "y" },
            { "old_string": "", "new_string": "z" },
        ] });
        let multi = EditDiff::of("MultiEdit", &multi).unwrap();
        assert_eq!(multi.summary(Tense::Done), "Added 2 lines, removed 1 line");
        let write = EditDiff::of("Write", &json!({ "content": "1\n2" })).unwrap();
        assert_eq!(
            (write.numbered(), write.summary(Tense::Done)),
            (true, "Wrote 2 lines".to_owned())
        );
        assert_eq!(EditDiff::of("Bash", &json!({})), None);
    }

    #[test]
    fn a_unified_diff_and_a_deleted_file_are_covered() {
        let patch = "@@ -1,2 +1,2 @@\n a\n-b\n+c\n@@ -9 +9,2 @@\n+d\n";
        let edit = EditDiff::of("Edit", &json!({ "patch": patch })).unwrap();
        assert_eq!(edit.summary(Tense::Done), "Added 2 lines, removed 1 line");
        assert_eq!(edit.marked(200).unwrap(), " a\n-b\n+c\n ⋯\n+d");
        let gone = EditDiff::of("Delete", &json!({ "content": "x\ny" })).unwrap();
        assert_eq!(gone.summary(Tense::Done), "Deleted 2 lines");
        assert_eq!(gone.marked(200).unwrap(), "-x\n-y");
    }

    #[test]
    fn marked_lines_say_how_many_do_not_fit() {
        let write = |content: &str| EditDiff::of("Write", &json!({ "content": content })).unwrap();
        assert_eq!(write("ab\ncd").marked(8).unwrap(), "+ab\n+cd");
        assert_eq!(
            write("ab\ncd\nef\ngh").marked(8).unwrap(),
            "+ab\n+cd\n… 2 more lines, not shown here"
        );
        assert_eq!(write("").marked(8), None);
    }

    #[test]
    fn a_patch_counts_what_the_file_lost_and_gained() {
        let lines = [" a", "-b", "+c", "+d"].map(str::to_owned).into();
        let hunk = Hunk {
            old_start: 1,
            new_start: 1,
            lines,
        };
        let patch = [hunk];
        assert_eq!(patch_summary(&patch), "Added 2 lines, removed 1 line");
        assert_eq!(marked_patch(&patch, 200).unwrap(), " a\n-b\n+c\n+d");
    }
}
