//! How much room the chat has. Below a width its buttons show their icon
//! and the value they read, not the words that go with them, so they fit
//! beside each other instead of running over.

use std::{cell::Cell, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{App, Pixels, Size, canvas, component::ActiveTheme as _, px};

/// The chat's width under which it is compact: about what the strip's
/// buttons need with their words.
pub const COMPACT_BELOW: f32 = 560.;

/// The width under which the strip's two ends do not fit beside each other
/// even as icons, so each has a line of its own.
const TIGHT_BELOW: f32 = 480.;

/// What a row leaves beside a box's text, in rems: the chat's sides, the
/// timeline, and the box's own gutter.
const ROW_MARGINS: f32 = 7.;
/// A character of the monospace font at the box's size, in rems.
const CHAR_REMS: f32 = 0.54;
const MIN_COLUMNS: u16 = 12;
const MAX_COLUMNS: u16 = 500;

/// The chat's size as last drawn; none before.
#[derive(Clone, Default)]
pub struct Fit {
    chat: Rc<Cell<Size<Pixels>>>,
    /// With what stands beside it.
    room: Rc<Cell<Size<Pixels>>>,
}

impl Fit {
    #[must_use]
    pub fn is_compact(&self) -> bool {
        is_compact(self.chat.get())
    }

    pub fn is_tight(&self) -> bool {
        is_tight(self.chat.get())
    }

    pub fn size(&self) -> Size<Pixels> {
        self.chat.get()
    }

    pub fn room(&self) -> Size<Pixels> {
        self.room.get()
    }

    /// Measures the chat with what stands beside it.
    pub fn room_probe(&self) -> impl IntoElement + use<> {
        let room = self.room.clone();
        canvas(move |bounds, _, _| room.set(bounds.size), |_, (), _, _| {})
            .absolute()
            .size_full()
    }

    /// About how many characters a tool's box shows in a row, which ends
    /// where a line wraps. Rather too few than too many, for what is counted
    /// by it to be cut where it is shown cut.
    pub fn columns(width: Pixels, cx: &App) -> usize {
        let rem = f32::from(cx.theme().font_size);
        let width = f32::from(width);
        let across = (width / rem - ROW_MARGINS) / CHAR_REMS;
        (MIN_COLUMNS..=MAX_COLUMNS)
            .take_while(|columns| f32::from(*columns) <= across)
            .last()
            .map_or(usize::from(MIN_COLUMNS), usize::from)
    }

    /// Measures the element it is the first child of, which is as wide as
    /// the chat whatever the chat holds, and redraws when the answer changes.
    pub fn probe(&self) -> impl IntoElement + use<> {
        let size = self.chat.clone();
        canvas(
            move |bounds, window, _| {
                let before = size.replace(bounds.size);
                let after = bounds.size;
                if is_compact(before) != is_compact(after) || is_tight(before) != is_tight(after) {
                    window.refresh();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }
}

fn is_tight(size: Size<Pixels>) -> bool {
    size.width > px(0.) && size.width < px(TIGHT_BELOW)
}

fn is_compact(size: Size<Pixels>) -> bool {
    size.width > px(0.) && size.width < px(COMPACT_BELOW)
}
