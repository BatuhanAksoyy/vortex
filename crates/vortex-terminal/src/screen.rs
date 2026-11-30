//! What is in sight, as runs of text alike in style, so the panel shapes a
//! run at a time instead of a cell at a time.

use alacritty_terminal::{
    event::EventListener,
    grid::Dimensions as _,
    index::{Column, Line, Point},
    selection::SelectionRange,
    term::{
        Term,
        cell::{Cell, Flags},
        color::Colors,
        point_to_viewport,
    },
    vte::ansi::{self, Color, NamedColor},
};

/// A color, left to the panel's theme where the program left it to the
/// terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Foreground,
    Background,
    /// Behind selected text.
    Selection,
    /// One of the sixteen colors themes name, `0..16`.
    Ansi(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoration {
    None,
    Underline,
    Strikethrough,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub foreground: Ink,
    pub background: Ink,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub decoration: Decoration,
}

/// Text that starts at `column` and covers `cells` cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub column: usize,
    pub cells: usize,
    pub text: String,
    pub style: Style,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Underline,
    Beam,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub line: usize,
    pub column: usize,
    pub shape: CursorShape,
    /// What is under it, drawn over a block cursor.
    pub text: String,
    /// Whether it covers two cells.
    pub wide: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    /// The lines in sight, top first. Blank stretches are left out.
    pub lines: Vec<Vec<Span>>,
    pub columns: usize,
    /// Where the cursor is, if it shows.
    pub cursor: Option<Cursor>,
}

pub(crate) fn read<T: EventListener>(term: &Term<T>) -> Screen {
    let content = term.renderable_content();
    let offset = content.display_offset;
    let selection = content.selection;
    let lines = (0..term.screen_lines())
        .map(|seen| {
            let line = Line(i32::try_from(seen).unwrap_or(i32::MAX) - offset_lines(offset));
            line_spans(term, line, selection.as_ref(), content.colors)
        })
        .collect();
    let cursor = point_to_viewport(offset, content.cursor.point).and_then(|seen| {
        let shape = shape(content.cursor.shape)?;
        let cell = &term.grid()[content.cursor.point];
        Some(Cursor {
            line: seen.line,
            column: seen.column.0,
            shape,
            text: cell_text(cell),
            wide: cell.flags.contains(Flags::WIDE_CHAR),
        })
    });
    Screen {
        lines,
        columns: term.columns(),
        cursor,
    }
}

pub(crate) fn text<T>(term: &Term<T>, lines: usize) -> String {
    let grid = term.grid();
    let bottom = grid.bottommost_line();
    // The screen's blank lines under the cursor are not counted, so a
    // screen's worth more is read and trimmed.
    let reach = lines.max(1).saturating_add(term.screen_lines());
    let reach = i32::try_from(reach).unwrap_or(i32::MAX);
    let top = Line(bottom.0.saturating_sub(reach).max(grid.topmost_line().0));
    let end = Point::new(bottom, grid.last_column());
    let text = term.bounds_to_string(Point::new(top, Column(0)), end);
    let kept: Vec<&str> = text.lines().map(str::trim_end).collect();
    let last = kept
        .iter()
        .rposition(|line| !line.is_empty())
        .map_or(0, |at| at + 1);
    let first = last.saturating_sub(lines.max(1));
    kept[first..last].join("\n")
}

fn offset_lines(offset: usize) -> i32 {
    i32::try_from(offset).unwrap_or(i32::MAX)
}

fn shape(shape: ansi::CursorShape) -> Option<CursorShape> {
    match shape {
        ansi::CursorShape::Block | ansi::CursorShape::HollowBlock => Some(CursorShape::Block),
        ansi::CursorShape::Underline => Some(CursorShape::Underline),
        ansi::CursorShape::Beam => Some(CursorShape::Beam),
        ansi::CursorShape::Hidden => None,
    }
}

fn line_spans<T>(
    term: &Term<T>,
    line: Line,
    selection: Option<&SelectionRange>,
    colors: &Colors,
) -> Vec<Span> {
    let row = &term.grid()[line];
    let mut spans: Vec<Span> = Vec::new();
    // A wide character keeps a run to itself, so what follows starts at its
    // own column whatever the font's width for it.
    let mut after_wide = false;
    for column in 0..term.columns() {
        let cell = &row[Column(column)];
        if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
            continue;
        }
        let selected =
            selection.is_some_and(|range| range.contains(Point::new(line, Column(column))));
        let style = style(cell, selected, colors);
        let wide = cell.flags.contains(Flags::WIDE_CHAR);
        let text = cell_text(cell);
        match spans.last_mut() {
            Some(last) if !wide && !after_wide && last.style == style => {
                last.text.push_str(&text);
                last.cells += 1;
            }
            _ => spans.push(Span {
                column,
                cells: if wide { 2 } else { 1 },
                text,
                style,
            }),
        }
        after_wide = wide;
    }
    spans
        .iter_mut()
        .filter(|span| plain(span))
        .for_each(trim_end);
    spans.retain(|span| !span.text.is_empty());
    spans
}

/// Spaces in it draw nothing: it has the terminal's own background.
fn plain(span: &Span) -> bool {
    span.style.background == Ink::Background && span.style.decoration == Decoration::None
}

fn trim_end(span: &mut Span) {
    let kept = span.text.trim_end_matches(' ').len();
    // A space is one byte and one cell.
    span.cells -= span.text.len() - kept;
    span.text.truncate(kept);
}

fn cell_text(cell: &Cell) -> String {
    if cell
        .flags
        .intersects(Flags::HIDDEN | Flags::LEADING_WIDE_CHAR_SPACER)
    {
        return " ".to_owned();
    }
    let mut text = String::from(cell.c);
    text.extend(cell.zerowidth().into_iter().flatten());
    text
}

fn style(cell: &Cell, selected: bool, colors: &Colors) -> Style {
    let flags = cell.flags;
    let (mut foreground, mut background) = (ink(cell.fg, colors), ink(cell.bg, colors));
    if flags.contains(Flags::INVERSE) {
        (foreground, background) = (background, foreground);
    }
    if selected {
        background = Ink::Selection;
    }
    let decoration = if flags.intersects(Flags::ALL_UNDERLINES) {
        Decoration::Underline
    } else if flags.contains(Flags::STRIKEOUT) {
        Decoration::Strikethrough
    } else {
        Decoration::None
    };
    Style {
        foreground,
        background,
        bold: flags.contains(Flags::BOLD),
        italic: flags.contains(Flags::ITALIC),
        faint: flags.contains(Flags::DIM),
        decoration,
    }
}

/// Colors a program set for this terminal come before the theme's.
fn ink(color: Color, colors: &Colors) -> Ink {
    let (set, named) = match color {
        Color::Spec(rgb) => return Ink::Rgb(rgb.r, rgb.g, rgb.b),
        Color::Indexed(index) => (colors[usize::from(index)], indexed(index)),
        Color::Named(name) => (colors[name], named(name)),
    };
    set.map_or(named, |rgb| Ink::Rgb(rgb.r, rgb.g, rgb.b))
}

fn named(name: NamedColor) -> Ink {
    let index = name as usize;
    let dim = NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize;
    if let Ok(ansi) = u8::try_from(index)
        && ansi < 16
    {
        Ink::Ansi(ansi)
    } else if dim.contains(&index) {
        Ink::Ansi(u8::try_from(index - dim.start()).unwrap_or(7))
    } else if name == NamedColor::Background {
        Ink::Background
    } else {
        Ink::Foreground
    }
}

/// The 256-color palette past the sixteen named colors: a 6×6×6 cube, then
/// a ramp of grays, as xterm has them.
fn indexed(index: u8) -> Ink {
    match index {
        0..16 => Ink::Ansi(index),
        16..232 => {
            let cube = index - 16;
            let level = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
            Ink::Rgb(level(cube / 36), level(cube % 36 / 6), level(cube % 6))
        }
        232.. => {
            let gray = 8 + 10 * (index - 232);
            Ink::Rgb(gray, gray, gray)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_256_colors_follow_xterm() {
        assert_eq!(indexed(4), Ink::Ansi(4));
        assert_eq!(indexed(16), Ink::Rgb(0, 0, 0));
        assert_eq!(indexed(196), Ink::Rgb(255, 0, 0));
        assert_eq!(indexed(231), Ink::Rgb(255, 255, 255));
        assert_eq!(indexed(232), Ink::Rgb(8, 8, 8));
        assert_eq!(indexed(255), Ink::Rgb(238, 238, 238));
    }

    #[test]
    fn named_colors_are_left_to_the_theme() {
        assert_eq!(named(NamedColor::Red), Ink::Ansi(1));
        assert_eq!(named(NamedColor::BrightWhite), Ink::Ansi(15));
        assert_eq!(named(NamedColor::DimGreen), Ink::Ansi(2));
        assert_eq!(named(NamedColor::Background), Ink::Background);
        assert_eq!(named(NamedColor::Cursor), Ink::Foreground);
    }
}
