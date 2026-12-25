//! Which harness a conversation is of, where more than one shows.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, TestSupportExt as _,
    component::{Icon, Sizable as _, tooltip::Tooltip},
    div,
};
use vortex_chat::Brand;

/// The mark of harness `agent`, which says its name when pointed at.
pub fn harness_mark(id: &'static str, agent: &str, cx: &App) -> impl IntoElement + use<> {
    let brand = Brand::of(agent);
    div()
        .id(id)
        .test_support()
        .aria_label(brand.title())
        .flex_none()
        .child(Icon::new(brand.icon()).xsmall().text_color(brand.color(cx)))
        .tooltip(move |window, cx| Tooltip::new(brand.title()).build(window, cx))
}
