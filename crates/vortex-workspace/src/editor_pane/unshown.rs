//! What a tab shows of a file that Vortex has no view for: what it is, why,
//! and the ways to open it elsewhere.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, FontWeight, SharedString, TestSupportExt,
    component::{ActiveTheme as _, Sizable as _, button::Button, h_flex, v_flex},
    div,
};

use super::document::file_title;
use crate::{menu_label::REVEAL, still::size_label};

pub(super) fn page(path: Option<&Path>, why: &SharedString, cx: &App) -> impl IntoElement + use<> {
    let path = path.unwrap_or(Path::new("")).to_path_buf();
    let size = std::fs::metadata(&path).map(|meta| size_label(meta.len()));
    let (open, reveal) = (path.clone(), path.clone());
    v_flex()
        .id("editor-unshown")
        .test_support()
        .aria_label(why.clone())
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .p_6()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(file_title(&path)),
        )
        .child(
            div()
                .max_w_96()
                .text_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(why.clone())
                .children(size.ok()),
        )
        .child(
            h_flex()
                .flex_wrap()
                .justify_center()
                .gap_2()
                .child(
                    Button::new("unshown-open")
                        .small()
                        .label("Open in Default App")
                        .on_click(move |_, _, cx| cx.open_with_system(&open)),
                )
                .child(
                    Button::new("unshown-reveal")
                        .small()
                        .label(REVEAL)
                        .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                ),
        )
}
