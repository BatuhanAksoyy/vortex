//! What menus share: labels that more than one shows, or that a long name
//! cannot widen past the window, and how tall a long one gets.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, SharedString, TestSupportExt as _, Window, component::menu::PopupMenu, div, px,
};

/// Shows a file in the system's file manager.
pub(crate) const REVEAL: &str = if cfg!(target_os = "macos") {
    "Reveal in Finder"
} else {
    "Open containing folder"
};

/// Past it a name in a menu is cut short.
const LABEL_MAX_WIDTH: f32 = 320.;

/// Past this many rows a menu scrolls. One that fits near its limit would
/// scroll by a few pixels.
const ROWS: usize = 20;
/// As tall as it gets then.
const MAX_HEIGHT: f32 = 560.;

/// `menu`, about to have `rows` rows, scrolled when it cannot show them all.
pub(crate) fn listing(menu: PopupMenu, rows: usize) -> PopupMenu {
    if rows > ROWS {
        menu.max_h(px(MAX_HEIGHT)).scrollable(true)
    } else {
        menu
    }
}

/// A menu item's label, cut short with an ellipsis past
/// `LABEL_MAX_WIDTH`: a plain item's label never shrinks, and a long one
/// runs out of the menu.
/// Named by the whole label, which the menu's own items are too.
pub(crate) fn truncated(
    label: SharedString,
) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
    move |_, _| {
        div()
            .id(SharedString::from(format!("menu-label-{label}")))
            .test_support()
            .aria_label(label.clone())
            .max_w(px(LABEL_MAX_WIDTH))
            .truncate()
            .child(label.clone())
            .into_any_element()
    }
}
