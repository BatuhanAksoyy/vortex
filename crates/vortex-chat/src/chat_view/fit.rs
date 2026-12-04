//! How much room the chat has. Below a width its buttons show their icon
//! and the value they read, not the words that go with them, so they fit
//! beside each other instead of running over.

use std::{cell::Cell, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{canvas, px};

/// The chat's width under which it is compact: about what the strip's
/// buttons need with their words.
pub const COMPACT_BELOW: f32 = 560.;

#[derive(Clone, Default)]
pub struct Fit(Rc<Cell<bool>>);

impl Fit {
    #[must_use]
    pub fn is_compact(&self) -> bool {
        self.0.get()
    }

    /// Measures the element it is the first child of, which is as wide as
    /// the chat whatever the chat holds, and redraws when the answer changes.
    pub fn probe(&self) -> impl IntoElement + use<> {
        let compact = self.0.clone();
        canvas(
            move |bounds, window, _| {
                let now = bounds.size.width < px(COMPACT_BELOW);
                if compact.replace(now) != now {
                    window.refresh();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }
}
