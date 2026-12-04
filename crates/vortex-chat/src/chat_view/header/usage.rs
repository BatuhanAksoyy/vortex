//! The usage button and its panel, in the title bar or the composer's strip.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, Hsla, TestSupportExt, WeakEntity,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Icon,
        button::{Button, ButtonVariants},
        h_flex,
        popover::Popover,
        v_flex,
    },
    div, px, relative,
};
use vortex_agent::{Usage, UsageWindow};

use super::ChatView;
const USAGE_PANEL_WIDTH: f32 = 260.;

use crate::{
    agent_state::tokens,
    clock,
    look::{ChatLook, UsageShown},
    scale::{ScaledButton as _, ScaledIcon as _, ScaledText as _},
};

/// The usage button and its panel: the fuller window's percent, and on a
/// click fresh numbers for both windows with their reset times. Shown before
/// any numbers came, so `/usage` always has a panel to open; its open state
/// lives in the view for that reason.
/// When the usage shown was reported, and until when asking for fresh
/// numbers is refused.
#[derive(Clone, Copy)]
pub(super) struct UsageTimes {
    pub(super) updated: Option<SystemTime>,
    pub(super) refused_until: Option<SystemTime>,
    pub(super) this_chat: ThisChat,
}

/// How the usage button is drawn.
#[derive(Clone, Copy)]
pub(super) struct Shown {
    pub(super) open: bool,
}

/// What this chat did: about how much of the session window it used, and
/// what for.
#[derive(Clone, Copy)]
pub(super) struct ThisChat {
    pub(super) share: Option<u8>,
    pub(super) turns: usize,
    pub(super) tokens: Option<vortex_agent::SpentTokens>,
    pub(super) files: usize,
}

pub(super) fn usage_meter(
    usage: Usage,
    times: UsageTimes,
    shown: Shown,
    view: WeakEntity<ChatView>,
    cx: &gpui_kit::App,
) -> impl IntoElement + use<> {
    let (label, color) = match meter_label(&usage, ChatLook::current(cx).usage) {
        Some((label, percent)) => (label, level_color(percent, cx)),
        None => ("Usage".to_owned(), cx.theme().muted_foreground),
    };
    // The window's length names it, as the short tags `5h` and `7d` do,
    // so the words are left to the name given to assistive tools.
    let days = usage.long_window_days.unwrap_or(7);
    let mut readings: Vec<_> = meter_parts(&label, days)
        .into_iter()
        .map(|(tag, percent)| {
            h_flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .line_height(relative(1.))
                        .text_caption()
                        .opacity(0.7)
                        .child(tag),
                )
                .child(div().line_height(relative(1.)).child(percent.to_owned()))
                .into_any_element()
        })
        .collect();
    if readings.is_empty() {
        readings.push(Icon::new(Lucide::Gauge).in_row().into_any_element());
    }
    let trigger = Button::new("chat-usage")
        .ghost()
        .control()
        .px_1p5()
        .accessibility_label(label.clone())
        .child(h_flex().gap_2().children(readings))
        .text_color(color)
        .tooltip("Plan usage");
    Popover::new("chat-usage-popover")
        .anchor(Anchor::TopRight)
        .trigger(trigger)
        .open(shown.open)
        .on_open_change(move |open, _, cx| {
            let _ = view.update(cx, |view, cx| view.set_usage_open(*open, cx));
        })
        .content(move |_, _, cx| usage_panel(usage, times, cx))
}

/// The meter's label as a tag and a percent for each window: `5h` for the
/// session, and the long window's length in days, `7d` for a week. A label
/// without a percent, as before any numbers came, gives none.
fn meter_parts(label: &str, long_days: u16) -> Vec<(String, &str)> {
    label
        .split(" · ")
        .filter_map(|part| {
            let (name, percent) = part.rsplit_once(' ')?;
            let tag = if name == "Session" {
                "5h".to_owned()
            } else {
                format!("{long_days}d")
            };
            percent.ends_with('%').then_some((tag, percent))
        })
        .collect()
}

/// The window nearer its limit, which is the one that stops the user
/// first; the session one on a tie. A plan may have only one, as Codex's
/// free plan has only the weekly.
pub(crate) fn fuller(usage: &Usage) -> Option<(&'static str, UsageWindow)> {
    let session = usage.session.map(|window| ("Session", window));
    let weekly = usage.weekly.map(|window| (long_name(usage), window));
    match (session, weekly) {
        (Some(session), Some(weekly)) if weekly.1.percent > session.1.percent => Some(weekly),
        (session, weekly) => session.or(weekly),
    }
}

/// What the meter reads with `shown`, and the percent it is colored by.
/// A window the plan lacks falls back to the fuller one.
pub(super) fn meter_label(usage: &Usage, shown: UsageShown) -> Option<(String, u8)> {
    let named =
        |name: &str, window: UsageWindow| (format!("{name} {}%", window.percent), window.percent);
    let picked = match shown {
        UsageShown::Session => usage.session.map(|window| named("Session", window)),
        UsageShown::Weekly => usage.weekly.map(|window| named(long_name(usage), window)),
        UsageShown::Both => usage.session.zip(usage.weekly).map(|(session, weekly)| {
            let label = format!(
                "Session {}% · {} {}%",
                session.percent,
                long_name(usage),
                weekly.percent
            );
            (label, session.percent.max(weekly.percent))
        }),
        UsageShown::Fuller => None,
    };
    picked.or_else(|| fuller(usage).map(|(name, window)| named(name, window)))
}

/// What the long window is called: weekly, or monthly for a 30-day one.
pub(in crate::chat_view) fn long_name(usage: &Usage) -> &'static str {
    match usage.long_window_days {
        Some(28..=31) => "Monthly",
        Some(_) => "Long",
        None => "Weekly",
    }
}

pub(super) fn usage_panel(
    usage: Usage,
    times: UsageTimes,
    cx: &gpui_kit::App,
) -> impl IntoElement + use<> {
    let now = SystemTime::now();
    let updated = (times.updated).map(|at| format!("Updated {}", clock::reset_label(at, now)));
    let refused = times.refused_until.map(|until| {
        format!(
            "This account's usage is not being given right now, as it was asked for too often. \
             Vortex asks again at {}; replies keep it current meanwhile.",
            clock::reset_label(until, now)
        )
    });
    v_flex()
        .id("chat-usage-panel")
        .test_support()
        .w(px(USAGE_PANEL_WIDTH))
        .gap_3()
        .children(
            usage
                .session
                .map(|w| usage_row("Current session", w, times.this_chat.share, now, cx)),
        )
        .children(
            usage
                .weekly
                .map(|w| usage_row(long_name(&usage), w, None, now, cx)),
        )
        .child(this_chat(times.this_chat, cx))
        .when(usage.session.is_none() && usage.weekly.is_none(), |this| {
            this.child(
                div()
                    .id("chat-usage-empty")
                    .test_support()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("No usage reported for this account yet."),
            )
        })
        .children(updated.map(|text| {
            div()
                .id("chat-usage-updated")
                .test_support()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(text)
        }))
        .children(refused.map(|text| {
            div()
                .id("chat-usage-refused")
                .test_support()
                .text_caption()
                .text_color(cx.theme().warning)
                .child(text)
        }))
}

/// A window's bar; `here`, this chat's part of it, shows at its end in the
/// accent color, after what the account used elsewhere.
pub(super) fn usage_row(
    name: &'static str,
    window: UsageWindow,
    here: Option<u8>,
    now: SystemTime,
    cx: &gpui_kit::App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let color = level_color(window.percent, cx);
    let resets = window
        .resets_at
        .map(|at| format!("Resets {}", clock::reset_label(at, now)));
    let here = here.map(|here| here.min(window.percent));
    let elsewhere = window.percent - here.unwrap_or(0);
    let part = |percent: u8| relative(f32::from(percent.min(100)) / 100.);
    let split = here.map(|here| format!("About {here}% in this chat, {elsewhere}% elsewhere"));
    v_flex()
        .gap_1()
        .text_sm()
        .child(
            h_flex().justify_between().child(name).child(
                div()
                    .text_color(color)
                    .child(format!("{}% used", window.percent)),
            ),
        )
        .child(
            h_flex()
                .h(px(6.))
                .w_full()
                .overflow_hidden()
                .rounded_full()
                .bg(theme.muted)
                .child(div().flex_none().h_full().bg(color).w(part(elsewhere)))
                .children(
                    here.map(|here| div().flex_none().h_full().bg(theme.primary).w(part(here))),
                ),
        )
        .children(split.map(|text| {
            div()
                .id("chat-usage-split")
                .test_support()
                .aria_label(gpui_kit::SharedString::from(text.clone()))
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(text)
        }))
        .children(resets.map(|text| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(text)
        }))
}

/// The chat's turns, tokens and changed files, which are what used its
/// part of the plan.
pub(super) fn this_chat(this_chat: ThisChat, cx: &gpui_kit::App) -> impl IntoElement + use<> {
    let plural = |count: usize, one: &str| {
        if count == 1 {
            format!("1 {one}")
        } else {
            format!("{count} {one}s")
        }
    };
    let mut parts = vec![plural(this_chat.turns, "message")];
    parts.extend(this_chat.tokens.map(|spent| {
        let (fresh, cached) = (tokens(spent.fresh()), tokens(spent.cached));
        format!("{fresh} new tokens, {cached} read from cache")
    }));
    parts.push(format!("{} changed", plural(this_chat.files, "file")));
    v_flex()
        .id("chat-usage-this-chat")
        .test_support()
        .gap_0p5()
        .text_sm()
        .child("This chat")
        .child(
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(parts.join(" · ")),
        )
}

pub(in crate::chat_view) fn level_color(percent: u8, cx: &gpui_kit::App) -> Hsla {
    match percent {
        0..80 => cx.theme().muted_foreground,
        80..100 => cx.theme().warning,
        _ => cx.theme().danger,
    }
}
