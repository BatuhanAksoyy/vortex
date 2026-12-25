//! An account's plan usage under its name in the accounts panel, as it was
//! last reported, so the user sees what is left before moving to it. One
//! bar holds both limits: the five-hour one in the full tone, the longer one
//! in a lighter one, each named under it with its percent and when it
//! resets. As in the usage panel, the color says only how near it is.

use std::cmp::Reverse;
use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Hsla, SharedString, TestSupportExt as _,
    component::{ActiveTheme, Colorize as _, h_flex, tooltip::Tooltip, v_flex},
    div, px, relative,
};
use vortex_agent::Usage;

use super::super::header::limit_color;
use crate::{clock, plan_limits::PlanLimit, scale::ScaledText as _};

const NOT_KNOWN: &str = "No usage reported yet";
/// How much of its own color the longer limit's fill keeps; the rest is
/// the track's.
const LIGHTER: f32 = 0.5;
const DOT: f32 = 6.;

/// What an added account last reported of its usage, and when.
#[derive(Clone)]
pub(super) struct RowUsage {
    pub(super) usage: Usage,
    pub(super) reported_at: Option<SystemTime>,
}

/// Both limits in one bar; the one reached instead while it is. `None`
/// shows that nothing is known yet.
pub(super) fn render(id: &str, usage: Option<&RowUsage>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let now = SystemTime::now();
    let lane = v_flex()
        .id(SharedString::from(format!("chat-account-usage-{id}")))
        .test_support()
        .mt_1()
        .text_caption()
        .text_color(theme.muted_foreground);
    let Some(usage) = usage.filter(|usage| known(&usage.usage)) else {
        return lane.aria_label(NOT_KNOWN).child(NOT_KNOWN);
    };
    let limited = (usage.usage.limited)
        .filter(|limited| limited.until.is_none_or(|until| until > now))
        .map(|limited| match limited.until {
            Some(until) => format!("Limit reached · resets {}", clock::reset_label(until, now)),
            None => "Limit reached".to_owned(),
        });
    let details = SharedString::from(details(usage, now));
    let lane = lane.tooltip(move |window, cx| Tooltip::new(details.clone()).build(window, cx));
    if let Some(text) = limited {
        return lane
            .aria_label(SharedString::from(text.clone()))
            .text_color(theme.danger)
            .child(text);
    }
    let fills = fills(&usage.usage, now, cx);
    let used = PlanLimit::all(&usage.usage)
        .map(|limit| used(limit, now))
        .collect::<Vec<_>>()
        .join(", ");
    lane.aria_label(SharedString::from(used))
        .child(bar(&fills, cx))
        .child(legend(&fills, now, cx))
}

fn known(usage: &Usage) -> bool {
    usage.session.is_some() || usage.weekly.is_some() || usage.limited.is_some()
}

/// "Weekly limit 30% used", or that it started over since.
fn used(limit: PlanLimit, now: SystemTime) -> String {
    if limit.window.is_over(now) {
        format!("{} reset", limit.name())
    } else {
        format!("{} {}% used", limit.name(), limit.percent())
    }
}

/// Each limit and the color of its fill: the five-hour one in its level's
/// full tone, the longer one in a lighter one.
fn fills(usage: &Usage, now: SystemTime, cx: &App) -> Vec<(PlanLimit, Hsla)> {
    let session = PlanLimit::session(usage);
    PlanLimit::all(usage)
        .map(|limit| {
            let color = limit_color(limit, now, cx);
            if Some(limit) == session {
                (limit, color)
            } else {
                (limit, color.mix(cx.theme().muted, LIGHTER))
            }
        })
        .collect()
}

/// The track with a fill for each limit that did not start over since. The
/// longer fill lies under the shorter, so both show whichever is further
/// along.
fn bar(fills: &[(PlanLimit, Hsla)], cx: &App) -> impl IntoElement + use<> {
    let now = SystemTime::now();
    // The five-hour one last, so it is on top when they are equal.
    let mut drawn: Vec<(u8, Hsla)> = fills
        .iter()
        .rev()
        .filter(|(limit, _)| !limit.window.is_over(now))
        .map(|(limit, color)| (limit.percent(), *color))
        .collect();
    drawn.sort_by_key(|(percent, _)| Reverse(*percent));
    div()
        .relative()
        .h(px(4.))
        .w_full()
        .overflow_hidden()
        .rounded_full()
        .bg(cx.theme().muted)
        .children(drawn.into_iter().map(|(percent, color)| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .rounded_full()
                .bg(color)
                .w(relative(f32::from(percent) / 100.))
        }))
}

/// Under the bar: each limit by a dot of its fill's color, its percent and
/// when it resets once that is known.
fn legend(fills: &[(PlanLimit, Hsla)], now: SystemTime, cx: &App) -> impl IntoElement + use<> {
    let foreground = cx.theme().foreground;
    let keys = fills.iter().map(|&(limit, color)| {
        let over = limit.window.is_over(now);
        let used = (!over).then(|| format!("{} {}%", limit.mark(), limit.percent()));
        let resets = limit
            .window
            .resets_at
            .map(|at| clock::reset_label(at, now))
            .map(|at| {
                if over {
                    format!("{} reset {at}", limit.mark())
                } else {
                    format!("resets {at}")
                }
            });
        let said = [used.clone(), resets.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        h_flex()
            // Under the lane's id, so each account's are apart.
            .id(SharedString::from(limit.mark()))
            .test_support()
            .aria_label(SharedString::from(said))
            .gap_1()
            .child(div().flex_none().size(px(DOT)).rounded_full().bg(color))
            .children(used.map(|used| div().text_color(foreground).child(used)))
            .children(resets)
    });
    h_flex()
        .flex_wrap()
        .mt_1()
        .gap_x_3()
        .children(keys.collect::<Vec<_>>())
}

/// How far along each limit is, when it resets and when the numbers were
/// reported, for the tooltip: an account not in use reports only when
/// asked.
fn details(usage: &RowUsage, now: SystemTime) -> String {
    let limits = PlanLimit::all(&usage.usage).map(|limit| match limit.resets(now) {
        Some(resets) => format!("{}. {resets}", used(limit, now)),
        None => used(limit, now),
    });
    let updated = (usage.reported_at).map(|at| format!("Updated {}", clock::reset_label(at, now)));
    limits.chain(updated).collect::<Vec<_>>().join("\n")
}
