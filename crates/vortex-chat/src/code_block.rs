//! The bordered, scrollable code box used for tool output and file diffs.
//! Each row's text is selectable on its own and takes part in the window's
//! selection, so a drag across rows copies them without their numbers.
//! Long lines wrap: the box is as wide as the chat and does not scroll
//! sideways. A copy button in its corner, shown while the pointer is over
//! it, copies every line, those left out of view too. An entry can hold two
//! boxes, a command and what it printed, each its own [`Part`].

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Rems, TestSupportExt,
    base::SelectableText,
    component::{ActiveTheme, clipboard::Clipboard, h_flex, v_flex},
    div, rems,
};
use vortex_agent::Hunk;

use crate::{
    edit_diff::{EditDiff, GAP, LineKind},
    transcript::EntryId,
};

/// Rows kept per block; the rest would never be read in a chat.
const MAX_ROWS: usize = 200;
/// The low bits of a row's document order, which hold its part and index.
const ROW_BITS: u32 = 17;
/// Output rows come after the command's in reading order.
const OUTPUT_ROWS: u64 = 1 << 16;
/// About eight rows, like the reference panel, before the box scrolls. As
/// the widths below, it grows with the interface's text.
const MAX_HEIGHT: Rems = rems(12.);
/// An edit asked about shows more at once, as it is what is decided on.
const ASKED_HEIGHT: Rems = rems(24.);
/// Rows a box is sure to show without scrolling.
pub const ROWS_IN_VIEW: usize = 8;
const GUTTER_REMS: f32 = 2.6;
/// About one digit of the monospace font at its usual size.
const DIGIT_REMS: f32 = 0.61;
/// Wide enough for the `$` that leads a command.
const PROMPT_WIDTH: Rems = rems(1.72);

/// Which of an entry's boxes a call draws; each has ids of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// A terminal's command, led by a `$`.
    Command,
    /// What a tool printed or changed.
    Output,
    /// The same, opened to its whole length.
    WholeOutput,
    /// An edit on the card that asks for leave to make it.
    Asked,
    /// One of several there.
    AskedAmong,
    /// What a connected app's tool was given.
    Given,
}

impl Part {
    fn box_id(self) -> &'static str {
        match self {
            Self::Command => "tool-command",
            Self::Output | Self::WholeOutput => "tool-output",
            Self::Asked | Self::AskedAmong => "asked-edit",
            Self::Given => "tool-given",
        }
    }

    fn copy_id(self) -> &'static str {
        match self {
            Self::Command => "tool-command-copy",
            Self::Output | Self::WholeOutput => "tool-output-copy",
            Self::Asked | Self::AskedAmong => "asked-edit-copy",
            Self::Given => "tool-given-copy",
        }
    }

    fn line_id(self) -> &'static str {
        match self {
            Self::Command => "command-line",
            Self::Asked | Self::AskedAmong => "asked-line",
            Self::Given => "given-line",
            _ => "line",
        }
    }

    fn first_row(self) -> u64 {
        match self {
            Self::Command | Self::Given => 0,
            _ => OUTPUT_ROWS,
        }
    }

    /// How tall the box may be before it scrolls.
    fn max_height(self) -> Option<Rems> {
        match self {
            Self::Command | Self::Given | Self::Output | Self::AskedAmong => Some(MAX_HEIGHT),
            Self::Asked => Some(ASKED_HEIGHT),
            Self::WholeOutput => None,
        }
    }
}

pub struct CodeLine {
    pub text: String,
    pub kind: LineKind,
    /// The line's number in its file, for a line of a patch.
    pub number: Option<usize>,
}

impl CodeLine {
    pub fn new(text: impl Into<String>, kind: LineKind) -> Self {
        Self {
            text: text.into(),
            kind,
            number: None,
        }
    }

    #[must_use]
    pub fn numbered(mut self, number: usize) -> Self {
        self.number = Some(number);
        self
    }
}

/// A patch's lines as `git diff` shows them: each numbered in the file it
/// stands in (a removed line in the old one), with a gap row between hunks.
pub fn patch_lines(patch: &[Hunk]) -> Vec<CodeLine> {
    let mut lines = Vec::new();
    for (index, hunk) in patch.iter().enumerate() {
        if index > 0 {
            lines.push(CodeLine::new(GAP, LineKind::Plain));
        }
        let (mut old, mut new) = (hunk.old_start, hunk.new_start);
        for line in &hunk.lines {
            let (kind, text) = match line.split_at_checked(1) {
                Some(("-", text)) => (LineKind::Removed, text),
                Some(("+", text)) => (LineKind::Added, text),
                Some((" ", text)) => (LineKind::Plain, text),
                // `\ No newline at end of file` and the like.
                _ => {
                    lines.push(CodeLine::new(line.as_str(), LineKind::Plain));
                    continue;
                }
            };
            let number = if kind == LineKind::Removed { old } else { new };
            old += usize::from(kind != LineKind::Added);
            new += usize::from(kind != LineKind::Removed);
            lines.push(CodeLine::new(text, kind).numbered(number));
        }
    }
    lines
}

/// How a box's rows are laid out, from its lines.
struct Layout {
    part: Part,
    numbered: bool,
    /// A patch shows numbers in the gutter, so its signs go before the text.
    signed: bool,
    /// The gutter's width; none for plain unnumbered output (a terminal's),
    /// which has nothing to put in one.
    gutter: Option<Rems>,
}

fn layout(part: Part, lines: &[CodeLine], numbered: bool) -> Layout {
    let shown = part == Part::Command
        || numbered
        || lines
            .iter()
            .any(|line| line.kind != LineKind::Plain || line.number.is_some());
    let width = match part {
        Part::Command => PROMPT_WIDTH,
        _ => gutter_width(lines),
    };
    Layout {
        part,
        numbered,
        signed: lines.iter().any(|line| line.number.is_some()),
        gutter: shown.then_some(width),
    }
}

/// What a row's gutter says: the `$` of a command, a line number, or a sign.
fn gutter_text(layout: &Layout, index: usize, line: &CodeLine, marker: &str) -> String {
    match (layout.part, layout.numbered, line.number) {
        (Part::Command, _, _) => prompt(index).to_owned(),
        (_, true, _) => (index + 1).to_string(),
        (_, false, Some(number)) => number.to_string(),
        (_, false, None) if layout.signed => String::new(),
        (_, false, None) => marker.to_owned(),
    }
}

fn row(
    entry: EntryId,
    layout: &Layout,
    index: usize,
    line: &CodeLine,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (background, marker) = match line.kind {
        LineKind::Plain => (None, ""),
        LineKind::Added => (Some(theme.success.opacity(0.25)), "+"),
        LineKind::Removed => (Some(theme.danger.opacity(0.25)), "-"),
    };
    let gutter = layout.gutter.map(|width| {
        div()
            .w(width)
            .flex_none()
            .pr_3()
            .text_right()
            .text_color(theme.muted_foreground)
            .child(gutter_text(layout, index, line, marker))
    });
    let text = shown_text(line, marker, layout.signed);
    h_flex()
        .when(gutter.is_none(), Styled::pl_2)
        .children(gutter)
        .items_start()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px_1()
                .when_some(background, Styled::bg)
                .child(row_text(entry, layout.part, index, text)),
        )
}

/// The box for `part` of transcript entry `entry`. `numbered` shows line
/// numbers from 1, which is only true for whole files.
pub fn render(
    entry: EntryId,
    part: Part,
    lines: &[CodeLine],
    numbered: bool,
    cx: &App,
) -> AnyElement {
    let layout = layout(part, lines, numbered);
    let rows = (lines.iter().take(MAX_ROWS).enumerate())
        .map(|(index, line)| row(entry, &layout, index, line, cx));
    let rows = v_flex().py_1().children(rows).children(left_out(lines, cx));
    div()
        .relative()
        .group(part.box_id())
        .child(scrolled(entry, part, rows, cx))
        .child(copy_button(entry, part, lines))
        .into_any_element()
}

/// The box itself, which scrolls once its rows pass `MAX_HEIGHT`.
fn scrolled(entry: EntryId, part: Part, rows: gpui_kit::Div, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    div()
        .id((part.box_id(), entry))
        .test_support()
        .when_some(part.max_height(), Styled::max_h)
        .overflow_y_scroll()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .text_sm()
        .font_family(theme.mono_font_family.clone())
        .child(rows)
}

/// Every line's text, at the box's top right while the pointer is over it.
fn copy_button(entry: EntryId, part: Part, lines: &[CodeLine]) -> impl IntoElement + use<> {
    let all: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    div()
        .absolute()
        .top_1()
        .right_1()
        .opacity(0.)
        .group_hover(part.box_id(), |style| style.opacity(1.))
        .child(
            Clipboard::new((part.copy_id(), entry))
                .tooltip("Copy")
                .value(all.join("\n")),
        )
}

/// A row's text, placed in reading order: the window copies a selection
/// in its participants' document order, which would otherwise be the same
/// for every row and leave them in no particular order.
fn row_text(entry: EntryId, part: Part, index: usize, text: String) -> SelectableText {
    let row = u64::try_from(index).unwrap_or(u64::MAX);
    SelectableText::new((part.line_id(), index), text)
        .document_order(entry << ROW_BITS | (part.first_row() + row))
}

/// The lines of an edit that has not run, or reported no patch.
pub fn edit_lines(diff: &EditDiff) -> Vec<CodeLine> {
    let lines = diff.lines.iter();
    lines
        .map(|(kind, line)| CodeLine::new(line.as_str(), *kind))
        .collect()
}

/// Says how many rows past `MAX_ROWS` the box leaves out, if any.
fn left_out(lines: &[CodeLine], cx: &App) -> Option<gpui_kit::Div> {
    let left_out = lines.len().checked_sub(MAX_ROWS).filter(|n| *n > 0)?;
    Some(
        div()
            .px_2()
            .text_color(cx.theme().muted_foreground)
            .child(format!("{left_out} more lines not shown")),
    )
}

/// Wide enough for the largest line number a patch shows.
fn gutter_width(lines: &[CodeLine]) -> Rems {
    let largest = lines
        .iter()
        .filter_map(|line| line.number)
        .max()
        .unwrap_or(0);
    let digits = largest.checked_ilog10().map_or(1, |log| log + 1);
    let digits = f32::from(u16::try_from(digits).unwrap_or(u16::MAX));
    rems(GUTTER_REMS.max(digits * DIGIT_REMS + 1.15))
}

/// The `$` that leads a command's first line.
fn prompt(index: usize) -> &'static str {
    if index == 0 { "$" } else { "" }
}

fn shown_text(line: &CodeLine, marker: &str, signed: bool) -> String {
    match (signed, line.text.is_empty()) {
        (true, _) => format!("{:1} {}", marker, line.text),
        (false, true) => " ".to_owned(),
        (false, false) => line.text.clone(),
    }
}

#[cfg(test)]
mod tests {
    use vortex_agent::Hunk;

    use super::{LineKind, patch_lines};

    fn hunk(old_start: usize, new_start: usize, lines: &[&str]) -> Hunk {
        let lines = lines.iter().map(|line| (*line).to_owned()).collect();
        Hunk {
            old_start,
            new_start,
            lines,
        }
    }

    #[test]
    fn a_patch_numbers_each_line_in_its_own_file() {
        let patch = [
            hunk(3, 3, &[" three", "-four", "+FOUR", "+4b", " five"]),
            hunk(20, 21, &["-twenty", "\\ No newline at end of file"]),
        ];
        let shown: Vec<_> = patch_lines(&patch)
            .into_iter()
            .map(|line| (line.number, line.kind, line.text))
            .collect();
        let line = |number, kind, text: &str| (number, kind, text.to_owned());
        assert_eq!(
            shown,
            [
                line(Some(3), LineKind::Plain, "three"),
                line(Some(4), LineKind::Removed, "four"),
                line(Some(4), LineKind::Added, "FOUR"),
                line(Some(5), LineKind::Added, "4b"),
                line(Some(6), LineKind::Plain, "five"),
                line(None, LineKind::Plain, "⋯"),
                line(Some(20), LineKind::Removed, "twenty"),
                line(None, LineKind::Plain, "\\ No newline at end of file"),
            ]
        );
    }
}
