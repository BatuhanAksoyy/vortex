//! How wide the tabs of a panel's strip are. Every one is as wide as the
//! others, so a long name does not crowd them out.

use gpui_kit::{Pixels, px};

/// This wide while there is room, and no less than the second.
const WIDTHS: (f32, f32) = (160., 90.);

/// How wide each of `count` tabs is with `room` for all of them.
pub fn tab_width(count: usize, room: Pixels) -> Pixels {
    let count = f32::from(u16::try_from(count.max(1)).unwrap_or(u16::MAX));
    let (most, least) = WIDTHS;
    px((f32::from(room) / count).clamp(least, most))
}
