//! What part of the history is in sight, for the scrollbar and the way back
//! down, and what is selected or cleared as a whole.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use alacritty_terminal::{
    grid::{Dimensions as _, Scroll},
    index::{Column, Point, Side},
    selection::{Selection, SelectionType},
    sync::FairMutex,
    term::{Term, TermMode},
};

use crate::{Listener, Terminal};

/// How far the terminal is scrolled, in lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// Lines above the screen that can be scrolled to.
    pub history: usize,
    /// How many of them the view is scrolled up by.
    pub up: usize,
    /// Lines in sight.
    pub lines: usize,
    /// Of the lines below the view, those that came since it was scrolled.
    pub new: usize,
}

/// Scrolls a terminal from where the terminal itself cannot be held.
#[derive(Clone)]
pub struct Scroller {
    term: Arc<FairMutex<Term<Listener>>>,
    /// [`Position::up`] when the user scrolled last.
    left: Arc<AtomicUsize>,
}

impl Scroller {
    pub(crate) fn new(term: Arc<FairMutex<Term<Listener>>>) -> Self {
        Self {
            term,
            left: Arc::default(),
        }
    }

    #[must_use]
    pub fn position(&self) -> Position {
        let term = self.term.lock();
        let up = term.grid().display_offset();
        Position {
            history: term.grid().history_size(),
            up,
            lines: term.screen_lines(),
            new: up.saturating_sub(self.left.load(Ordering::Relaxed)),
        }
    }

    /// Shows the view `up` lines above the newest.
    pub fn scroll_to(&self, up: usize) {
        let mut term = self.term.lock();
        let whole = |lines: usize| i32::try_from(lines).unwrap_or(i32::MAX);
        let by = whole(up) - whole(term.grid().display_offset());
        term.scroll_display(Scroll::Delta(by));
        self.left_at(&term);
    }

    pub(crate) fn left_at(&self, term: &Term<Listener>) {
        let up = term.grid().display_offset();
        self.left.store(up, Ordering::Relaxed);
    }
}

impl Terminal {
    #[must_use]
    pub fn scroller(&self) -> Scroller {
        self.scroller.clone()
    }

    /// Whether a full-screen program has the screen, which has no history.
    #[must_use]
    pub fn is_full_screen(&self) -> bool {
        self.term.lock().mode().contains(TermMode::ALT_SCREEN)
    }

    pub fn select_all(&self) {
        let mut term = self.term.lock();
        let first = Point::new(term.topmost_line(), Column(0));
        let last = Point::new(term.bottommost_line(), term.last_column());
        let mut selection = Selection::new(SelectionType::Simple, first, Side::Left);
        selection.update(last, Side::Right);
        term.selection = Some(selection);
    }

    /// Forgets the history and has the shell draw its line on top, as it
    /// does for Ctrl+L.
    pub fn clear(&self) {
        self.term.lock().grid_mut().clear_history();
        self.write(vec![0x0c]);
    }
}
