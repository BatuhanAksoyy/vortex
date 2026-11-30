//! When a message was sent, over it on the right: the time of day, with
//! the whole date in its tooltip.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, SharedString, TestSupportExt as _,
    component::{ActiveTheme as _, h_flex, tooltip::Tooltip},
    div,
};

use crate::{clock, scale::ScaledText as _, transcript::EntryId};

pub(super) fn time(id: EntryId, at: SystemTime, cx: &App) -> AnyElement {
    let shown = clock::sent_label(at, SystemTime::now());
    let full = SharedString::from(clock::full_label(at));
    h_flex()
        .justify_end()
        .child(
            div()
                .id(("user-sent", id))
                .test_support()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(shown)
                .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx)),
        )
        .into_any_element()
}
