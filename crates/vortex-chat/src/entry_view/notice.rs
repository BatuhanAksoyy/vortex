//! A line of Vortex's own between the agent's: a turn's end, a warning, or
//! a failure told in a sentence with the agent's own words behind it and
//! what to do about it.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, SharedString, TestSupportExt,
    component::{ActiveTheme, button::Button, h_flex},
    div,
};

use super::{EntryContext, toggle, tool_body::output_box};
use crate::{
    chat_view::Remedy,
    code_block::Keep,
    failure,
    scale::{ScaledButton as _, ScaledText as _},
    transcript::Tone,
};

pub(super) fn render(text: &str, tone: Tone, context: &EntryContext, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let color = match tone {
        Tone::Plain => theme.muted_foreground,
        Tone::Warning | Tone::Stopped => theme.warning,
        Tone::Error | Tone::Failure => theme.danger,
    };
    let sentence = match tone {
        Tone::Plain | Tone::Warning | Tone::Stopped => None,
        Tone::Error => failure::sentence(text),
        Tone::Failure => failure::of_turn(text, context.agent),
    };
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
            let output = context
                .toggled
                .then(|| output_box(text, Keep::Start, context, cx));
            notice
                .child(details_toggle(context, cx))
                .children(output.flatten())
        })
        .children(context.remedy.map(|remedy| offer(remedy, context)))
        .into_any_element()
}

fn offer(remedy: Remedy, context: &EntryContext) -> impl IntoElement + use<> {
    let view = context.view.clone();
    let id = match remedy {
        Remedy::TryAgain => "notice-try-again",
        Remedy::SignIn => "notice-sign-in",
        Remedy::Compact => "notice-compact",
        Remedy::Continue => "notice-continue",
    };
    let button = Button::new(id)
        .outline()
        .control_labelled(remedy.icon(), remedy.label())
        .on_click(move |_, window, cx| {
            let _ = view.update(cx, |view, cx| view.apply_remedy(remedy, window, cx));
        });
    h_flex().pt_2().child(button)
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
