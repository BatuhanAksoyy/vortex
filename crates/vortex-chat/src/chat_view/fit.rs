//! How much room the chat has. Below a width its buttons show their icon
//! and the value they read, not the words that go with them, so they fit
//! beside each other instead of running over.

use std::{cell::Cell, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{Pixels, Size, canvas, px};

/// The chat's width under which it is compact: about what the strip's
/// buttons need with their words.
pub const COMPACT_BELOW: f32 = 560.;

/// The width under which the strip's two ends do not fit beside each other
/// even as icons, so each has a line of its own.
const TIGHT_BELOW: f32 = 480.;

/// The chat's size as last drawn; none before.
#[derive(Clone, Default)]
pub struct Fit(Rc<Cell<Size<Pixels>>>);

impl Fit {
    #[must_use]
    pub fn is_compact(&self) -> bool {
        is_compact(self.0.get())
    }

    pub fn is_tight(&self) -> bool {
        is_tight(self.0.get())
    }

    pub fn size(&self) -> Size<Pixels> {
        self.0.get()
    }

    /// Measures the element it is the first child of, which is as wide as
    /// the chat whatever the chat holds, and redraws when the answer changes.
    pub fn probe(&self) -> impl IntoElement + use<> {
        let size = self.0.clone();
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
