//! How much room a view has in its tab, and how much of it code needs.

use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Pixels, Size, canvas, component::ActiveTheme as _, px};

/// Lines of code are read whole with this many columns.
const COLUMNS: f32 = 80.;
/// A column of the monospace fonts, by the size of the text.
const COLUMN: f32 = 0.6;
/// The line numbers and the marks beside them.
const GUTTER: f32 = 56.;

/// The width in which code reads well.
pub fn readable_width(cx: &App) -> Pixels {
    cx.theme().mono_font_size * (COLUMNS * COLUMN) + px(GUTTER)
}

/// Fills the view and tells `keep` how large it is, each time that changes.
pub(super) fn measured<V: 'static>(
    known: Size<Pixels>,
    keep: fn(&mut V, Size<Pixels>),
    cx: &Context<V>,
) -> impl IntoElement + use<V> {
    let view = cx.weak_entity();
    canvas(
        move |bounds, _, cx: &mut App| {
            if bounds.size == known {
                return;
            }
            let _ = view.update(cx, |view, cx| {
                keep(view, bounds.size);
                cx.notify();
            });
        },
        |_, (), _, _| {},
    )
    .absolute()
    .inset_0()
    .size_full()
}
