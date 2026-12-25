//! Words looked for in the terminal and its history, and what in it names a
//! file or an address.

use std::ops::RangeInclusive;

use alacritty_terminal::{
    grid::Dimensions as _,
    index::{Column, Direction, Line, Point, Side},
    selection::{Selection, SelectionType},
    term::{
        Term,
        cell::Flags,
        point_to_viewport,
        search::{RegexIter, RegexSearch},
    },
};

use crate::{Listener, Spot, Terminal, point};

/// More are of no use to go through.
const MOST: usize = 1000;

/// A place in the terminal the words looked for are at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found(RangeInclusive<Point>);

/// Cells next to each other on a line in sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub line: usize,
    pub column: usize,
    pub cells: usize,
}

/// Something in sight that names a file or an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub target: String,
    pub at: Vec<Stretch>,
}

impl Terminal {
    /// Where `words` are, the oldest first. Case counts once they hold an
    /// upper-case letter.
    #[must_use]
    pub fn find(&self, words: &str) -> Vec<Found> {
        if words.is_empty() {
            return Vec::new();
        }
        let Ok(mut search) = RegexSearch::new(&escaped(words)) else {
            return Vec::new();
        };
        let term = self.term.lock();
        let first = Point::new(term.topmost_line(), Column(0));
        let last = Point::new(term.bottommost_line(), term.last_column());
        // From the newest, so those left out of many are the oldest.
        let found = RegexIter::new(last, first, Direction::Left, &term, &mut search);
        let mut found: Vec<Found> = found.take(MOST).map(Found).collect();
        found.reverse();
        found
    }

    /// Selects `found` and brings it into sight.
    pub fn show(&self, found: &Found) {
        let mut term = self.term.lock();
        let mut selection = Selection::new(SelectionType::Simple, *found.0.start(), Side::Left);
        selection.update(*found.0.end(), Side::Right);
        term.selection = Some(selection);
        term.scroll_to_point(*found.0.start());
        self.scroller.left_at(&term);
    }

    /// The cells of `found` that are in sight.
    #[must_use]
    pub fn in_sight(&self, found: &[Found]) -> Vec<Stretch> {
        let term = self.term.lock();
        let ranges = found.iter().map(|found| &found.0);
        ranges.flat_map(|range| stretches(&term, range)).collect()
    }

    /// What `spot` is on that may name a file or an address.
    #[must_use]
    pub fn link_at(&self, spot: Spot) -> Option<Link> {
        link_at(&self.term.lock(), spot)
    }
}

/// `words` as a pattern that stands for itself.
fn escaped(words: &str) -> String {
    let mut pattern = String::new();
    for letter in words.chars() {
        if r"\.+*?()|[]{}^$#&-~".contains(letter) {
            pattern.push('\\');
        }
        pattern.push(letter);
    }
    pattern
}

fn stretches<T>(term: &Term<T>, range: &RangeInclusive<Point>) -> Vec<Stretch> {
    let (start, end) = (*range.start(), *range.end());
    let lines = start.line.0..=end.line.0;
    let on_line = lines.filter_map(|line| {
        let line = Line(line);
        let first = if line == start.line {
            start.column
        } else {
            Column(0)
        };
        let last = if line == end.line {
            end.column
        } else {
            term.last_column()
        };
        let seen = point_to_viewport(term.grid().display_offset(), Point::new(line, first))?;
        (seen.line < term.screen_lines()).then(|| Stretch {
            line: seen.line,
            column: first.0,
            cells: last.0 - first.0 + 1,
        })
    });
    on_line.collect()
}

pub(crate) fn link_at(term: &Term<Listener>, spot: Spot) -> Option<Link> {
    let (at, _) = point(term, spot);
    let named = |at: Point| term.grid()[at].hyperlink();
    if let Some(link) = named(at) {
        let mut range = at..=at;
        let line = |column| Point::new(at.line, Column(column));
        while range.start().column.0 > 0
            && named(line(range.start().column.0 - 1)).as_ref() == Some(&link)
        {
            range = line(range.start().column.0 - 1)..=*range.end();
        }
        while *range.end() < line(term.last_column().0)
            && named(line(range.end().column.0 + 1)).as_ref() == Some(&link)
        {
            range = *range.start()..=line(range.end().column.0 + 1);
        }
        return Some(Link {
            target: link.uri().to_owned(),
            at: stretches(term, &range),
        });
    }
    // The whole line, also where it goes on in the next for want of room.
    let (start, end) = (term.line_search_left(at), term.line_search_right(at));
    let mut letters: Vec<(char, Point)> = Vec::new();
    for line in start.line.0..=end.line.0 {
        let cells = (0..term.columns()).map(|column| Point::new(Line(line), Column(column)));
        letters.extend(
            cells
                .map(|at| (&term.grid()[at], at))
                .filter(|(cell, _)| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
                .map(|(cell, at)| (cell.c, at)),
        );
    }
    let place = letters.iter().position(|(_, point)| *point == at)?;
    let text: Vec<char> = letters.iter().map(|(letter, _)| *letter).collect();
    let (first, last) = word_at(&text, place)?;
    Some(Link {
        target: text[first..=last].iter().collect(),
        at: stretches(term, &(letters[first].1..=letters[last].1)),
    })
}

/// The first and the last letter of the word at `place` that can name a file
/// or an address: what stands around such a name is no part of it.
fn word_at(text: &[char], place: usize) -> Option<(usize, usize)> {
    let parts = |letter: char| letter.is_whitespace() || "\"'`<>|()[]{},;│".contains(letter);
    if parts(*text.get(place)?) {
        return None;
    }
    let before = text[..place].iter().rposition(|letter| parts(*letter));
    let after = text[place..].iter().position(|letter| parts(*letter));
    let first = before.map_or(0, |at| at + 1);
    let end = after.map_or(text.len(), |at| place + at);
    let last = first
        + text[first..end]
            .iter()
            .rposition(|it| !".:!?".contains(*it))?;
    (place <= last).then_some((first, last))
}
