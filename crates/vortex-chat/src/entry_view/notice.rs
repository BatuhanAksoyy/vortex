//! A line of Vortex's own between the agent's: a turn's end, or a failure
//! told in a sentence with the agent's own words behind it.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, SharedString, TestSupportExt, component::ActiveTheme, div};

use super::{EntryContext, toggle, tool_body::output_box};
use crate::{failure, scale::ScaledText as _};

pub(super) fn render(text: &str, is_error: bool, context: &EntryContext, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let color = if is_error {
        theme.danger
    } else {
        theme.muted_foreground
    };
    let sentence = is_error.then(|| failure::sentence(text)).flatten();
    let details = sentence.is_some();
    let shown = SharedString::from(sentence.unwrap_or_else(|| text.to_owned()));
    div()
        .id(("notice", context.id))
        .test_support()
        .aria_label(shown.clone())
        .pb_3()
        .text_sm()
        .text_color(color)
        .child(shown)
        .when(details, |notice| {
            let output = context.toggled.then(|| output_box(text, context, cx));
            notice
                .child(details_toggle(context, cx))
                .children(output.flatten())
        })
        .into_any_element()
}

fn details_toggle(context: &EntryContext, cx: &App) -> impl IntoElement + use<> {
    let label = if context.toggled {
        "Hide details"
    } else {
        "Details"
    };
    div()
        .id(("notice-details", context.id))
        .test_support()
        .aria_label(label)
        .pt_1()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .cursor_pointer()
        .child(label)
        .on_click(toggle(context))
}
