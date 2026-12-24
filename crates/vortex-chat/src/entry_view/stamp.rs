//! When an entry began, and how long a tool call ran or has been running,
//! shown over its row's corner while the pointer is on the row. A message
//! the user sent says so above it all the time.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, SharedString, TestSupportExt as _, component::ActiveTheme as _, div,
};

use super::EntryContext;
use crate::{
    clock,
    scale::ScaledText as _,
    transcript::{Entry, Times},
};

/// `row` with its times, when `entry` has any.
pub(crate) fn stamped(
    entry: &Entry,
    context: &EntryContext,
    row: AnyElement,
    cx: &App,
) -> AnyElement {
    let id = context.id;
    let Some(times) = context.times.filter(|_| !matches!(entry, Entry::User(_))) else {
        return row;
    };
    let said = SharedString::from(said(entry, times, context.live, SystemTime::now()));
    let group = SharedString::from(format!("entry-{id}"));
    let theme = cx.theme();
    let badge = div()
        .id(("entry-time", id))
        .test_support()
        .aria_label(said.clone())
        .absolute()
        .top_0()
        .right_0()
        .px_1p5()
        .rounded(theme.radius)
        .bg(theme.background)
        .text_caption()
        .text_color(theme.muted_foreground)
        .invisible()
        .group_hover(group.clone(), gpui_kit::Styled::visible)
        .child(said);
    div()
        .relative()
        .group(group)
        .child(row)
        .child(badge)
        .into_any_element()
}

fn said(entry: &Entry, times: Times, live: bool, now: SystemTime) -> String {
    let began = clock::stamp_label(times.began, now);
    let running = live && matches!(entry, Entry::Tool { result: None, .. });
    let until = times.ended.or_else(|| running.then_some(now));
    let Some(took) = until.and_then(|end| end.duration_since(times.began).ok()) else {
        return began;
    };
    let took = clock::took(took);
    if running {
        format!("{began} · running {took}")
    } else {
        format!("{began} · {took}")
    }
}
