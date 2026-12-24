//! What an editor does to whole lines, on the text alone.

use std::ops::Range;

use crate::CommentMarks;

/// A change of one stretch of a text, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
    /// What is selected in the text it leaves.
    pub selected: Range<usize>,
}

/// What to do to the lines a selection touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineChange {
    MoveUp,
    MoveDown,
    CopyUp,
    CopyDown,
    Delete,
    /// Puts an empty line above them, indented as they are.
    InsertAbove,
    InsertBelow,
    /// Makes them comments, or no longer.
    ToggleComment(CommentMarks),
}

/// `change` made to the lines `selected` touches; `None` when there is
/// nothing to do.
#[must_use]
pub fn change_lines(text: &str, selected: &Range<usize>, change: LineChange) -> Option<Edit> {
    let lines = Lines::of(text, selected);
    match change {
        LineChange::MoveUp => lines.moved_up(selected),
        LineChange::MoveDown => lines.moved_down(selected),
        LineChange::CopyUp => Some(lines.copied(selected.clone())),
        LineChange::CopyDown => {
            let by = lines.block.len() + lines.line_break().len();
            Some(lines.copied(shifted(selected, by)))
        }
        LineChange::Delete => Some(lines.deleted()),
        LineChange::InsertAbove => {
            let (indent, end) = (lines.indent(), lines.line_break());
            let at = lines.block.start;
            Some(insertion(at, format!("{indent}{end}"), at + indent.len()))
        }
        LineChange::InsertBelow => {
            let (indent, end) = (lines.indent(), lines.line_break());
            let at = lines.block.end;
            let cursor = at + end.len() + indent.len();
            Some(insertion(at, format!("{end}{indent}"), cursor))
        }
        LineChange::ToggleComment(marks) => lines.commented(selected, marks),
    }
}

/// The lines `selected` touches with the end of the last of them.
#[must_use]
pub fn whole_lines(text: &str, selected: &Range<usize>) -> Range<usize> {
    let lines = Lines::of(text, selected);
    let end = lines.break_after().map_or(text.len(), |after| after.end);
    lines.block.start..end
}

/// Where Home goes from `cursor`: to the first letter of its line, and from
/// there to the line's start.
#[must_use]
pub fn line_home(text: &str, cursor: usize) -> usize {
    let lines = Lines::of(text, &(cursor..cursor));
    let first = lines.block.start + lines.indent().len();
    if cursor == first {
        lines.block.start
    } else {
        first
    }
}

/// `selected` put between the brackets or quotes that `typed` opens.
#[must_use]
pub fn surround(text: &str, selected: &Range<usize>, typed: &str) -> Option<Edit> {
    let close = match typed {
        "(" => ")",
        "[" => "]",
        "{" => "}",
        "\"" | "'" | "`" => typed,
        _ => return None,
    };
    let inside = text
        .get(selected.clone())
        .filter(|inside| !inside.is_empty())?;
    Some(Edit {
        range: selected.clone(),
        text: format!("{typed}{inside}{close}"),
        selected: shifted(selected, typed.len()),
    })
}

/// The word at `cursor`, which may stand at either end of it.
#[must_use]
pub fn word_at(text: &str, cursor: usize) -> Option<Range<usize>> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let (before, after) = text.split_at_checked(cursor)?;
    let start = before.trim_end_matches(part).len();
    let end = text.len() - after.trim_start_matches(part).len();
    (start < end).then_some(start..end)
}

/// The next place after `selected` that reads the same, from the start again
/// past the end.
#[must_use]
pub fn next_same(text: &str, selected: &Range<usize>) -> Option<Range<usize>> {
    let wanted = text
        .get(selected.clone())
        .filter(|wanted| !wanted.is_empty())?;
    let after = text[selected.end..]
        .find(wanted)
        .map(|at| selected.end + at);
    let at = after.or_else(|| text.find(wanted))?;
    let found = at..at + wanted.len();
    (found != *selected).then_some(found)
}

fn shifted(range: &Range<usize>, by: usize) -> Range<usize> {
    range.start + by..range.end + by
}

fn insertion(at: usize, text: String, cursor: usize) -> Edit {
    Edit {
        range: at..at,
        text,
        selected: cursor..cursor,
    }
}

/// The lines a selection touches, in the text around them.
struct Lines<'a> {
    text: &'a str,
    /// Without the end of the last one.
    block: Range<usize>,
}

impl<'a> Lines<'a> {
    fn of(text: &'a str, selected: &Range<usize>) -> Self {
        let start = text[..selected.start].rfind('\n').map_or(0, |at| at + 1);
        // One selected up to the start of a line does not touch that line.
        let bytes = text.as_bytes();
        let whole = selected.end > selected.start && bytes[selected.end - 1] == b'\n';
        let from = if whole {
            selected.end - 1
        } else {
            selected.end
        };
        let end = text[from..].find('\n').map_or(text.len(), |at| from + at);
        let end = if end > start && bytes[end - 1] == b'\r' && end < text.len() {
            end - 1
        } else {
            end
        };
        Self {
            text,
            block: start..end,
        }
    }

    fn block_text(&self) -> &'a str {
        &self.text[self.block.clone()]
    }

    /// What ends the last line, unless the text does.
    fn break_after(&self) -> Option<Range<usize>> {
        let after = &self.text[self.block.end..];
        let length = match after.as_bytes() {
            [b'\r', b'\n', ..] => 2,
            [b'\n', ..] => 1,
            _ => return None,
        };
        Some(self.block.end..self.block.end + length)
    }

    fn break_before(&self) -> Option<Range<usize>> {
        let before = &self.text[..self.block.start];
        let length = if before.ends_with("\r\n") {
            2
        } else {
            usize::from(before.ends_with('\n'))
        };
        (length > 0).then(|| self.block.start - length..self.block.start)
    }

    /// How the lines here end.
    fn line_break(&self) -> &'a str {
        let around = self.break_after().or_else(|| self.break_before());
        around.map_or("\n", |range| &self.text[range])
    }

    fn indent(&self) -> &'a str {
        let line = self.block_text().lines().next().unwrap_or_default();
        &line[..line.len() - line.trim_start().len()]
    }

    fn moved_up(&self, selected: &Range<usize>) -> Option<Edit> {
        let between = self.break_before()?;
        let above = Lines::of(self.text, &(between.start..between.start)).block;
        let (moved, passed) = (self.block_text(), &self.text[above.clone()]);
        let by = self.block.start - above.start;
        Some(Edit {
            text: format!("{moved}{}{passed}", &self.text[between]),
            range: above.start..self.block.end,
            selected: selected.start - by..(selected.end - by).min(above.start + moved.len()),
        })
    }

    fn moved_down(&self, selected: &Range<usize>) -> Option<Edit> {
        let between = self.break_after()?;
        let below = Lines::of(self.text, &(between.end..between.end)).block;
        let (moved, passed) = (self.block_text(), &self.text[below.clone()]);
        let by = passed.len() + between.len();
        let end = self.block.start + by + moved.len();
        Some(Edit {
            text: format!("{passed}{}{moved}", &self.text[between]),
            range: self.block.start..below.end,
            selected: selected.start + by..(selected.end + by).min(end),
        })
    }

    fn copied(&self, selected: Range<usize>) -> Edit {
        let at = self.block.start;
        Edit {
            range: at..at,
            text: format!("{}{}", self.block_text(), self.line_break()),
            selected,
        }
    }

    fn deleted(&self) -> Edit {
        let range = match (self.break_after(), self.break_before()) {
            (Some(after), _) => self.block.start..after.end,
            (None, Some(before)) => before.start..self.block.end,
            (None, None) => self.block.clone(),
        };
        let at = range.start;
        Edit {
            range,
            text: String::new(),
            selected: at..at,
        }
    }

    fn commented(&self, selected: &Range<usize>, marks: CommentMarks) -> Option<Edit> {
        let block = self.block_text();
        let words = || block.lines().filter(|line| !line.trim().is_empty());
        let already = words().all(|line| uncommented(line, marks).is_some());
        let margin = words().map(|line| line.len() - line.trim_start().len());
        let margin = margin.min()?;
        let changed: Vec<String> = block
            .split('\n')
            .map(|line| match line {
                _ if line.trim().is_empty() => line.to_owned(),
                _ if already => uncommented(line, marks).unwrap_or_else(|| line.to_owned()),
                _ => commented(line, margin, marks),
            })
            .collect();
        let text = changed.join("\n");
        let selected = if selected.is_empty() {
            let at = cursor_after(block, &text, selected.start - self.block.start);
            self.block.start + at..self.block.start + at
        } else {
            self.block.start..self.block.start + text.len()
        };
        Some(Edit {
            range: self.block.clone(),
            text,
            selected,
        })
    }
}

/// Where a cursor at `cursor` of `before` is once it became `after`, a mark
/// put in front of or taken from the words of the line.
fn cursor_after(before: &str, after: &str, cursor: usize) -> usize {
    let shared = before.bytes().zip(after.bytes());
    let shared = shared.take_while(|(one, other)| one == other).count();
    if cursor < shared {
        return cursor;
    }
    let from_end = before.len() - cursor;
    let at = after.len().saturating_sub(from_end).max(shared);
    (0..=at)
        .rev()
        .find(|at| after.is_char_boundary(*at))
        .unwrap_or_default()
}

fn commented(line: &str, margin: usize, marks: CommentMarks) -> String {
    let (margin, words) = line.split_at(margin);
    let ended = words.strip_suffix('\r');
    let (words, end) = ended.map_or((words, ""), |words| (words, "\r"));
    let before = marks.before;
    if marks.after.is_empty() {
        format!("{margin}{before} {words}{end}")
    } else {
        format!("{margin}{before} {words} {}{end}", marks.after)
    }
}

fn uncommented(line: &str, marks: CommentMarks) -> Option<String> {
    let margin = &line[..line.len() - line.trim_start().len()];
    let words = line.trim_start().strip_prefix(marks.before)?;
    let words = words.strip_prefix(' ').unwrap_or(words);
    if marks.after.is_empty() {
        return Some(format!("{margin}{words}"));
    }
    let end = if words.ends_with('\r') { "\r" } else { "" };
    let words = words.trim_end().strip_suffix(marks.after)?;
    let words = words.strip_suffix(' ').unwrap_or(words);
    Some(format!("{margin}{words}{end}"))
}

#[cfg(test)]
mod tests;
