//! The usage button, in the title bar or the composer's strip, which opens
//! the usage panel.

mod panel;

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, Hsla, WeakEntity,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Icon,
        button::{Button, ButtonVariants},
        h_flex,
        popover::Popover,
    },
    div, relative,
};
use vortex_agent::Usage;

pub(super) use panel::{Offers, ThisChat, UsagePanel};

use super::ChatView;
use crate::{
    look::{ChatLook, UsageShown},
    plan_limits::PlanLimit,
    scale::{ScaledButton as _, ScaledIcon as _},
};

/// The usage button and its panel: the fuller limit's percent, and on a
/// click fresh numbers for each limit with their reset times. Shown before
/// any numbers came, so `/usage` always has a panel to open; its open state
/// lives in the view for that reason.
pub(super) fn usage_meter(
    panel: UsagePanel,
    open: bool,
    view: WeakEntity<ChatView>,
    cx: &gpui_kit::App,
) -> impl IntoElement + use<> {
    let now = SystemTime::now();
    let limits = shown_limits(&panel.usage, ChatLook::current(cx).usage, now);
    let label = limits
        .iter()
        .map(|limit| format!("{} {}%", limit.name(), limit.percent()))
        .collect::<Vec<_>>()
        .join(", ");
    let label = if limits.is_empty() { "Usage" } else { &label }.to_owned();
    let mut readings: Vec<_> = limits
        .iter()
        .map(|limit| {
            h_flex()
                .items_center()
                .gap_1()
                .when(limit.is_near(now) || limit.percent() >= 100, |reading| {
                    reading.child(Icon::new(Lucide::TriangleAlert).in_row())
                })
                // The mark has the percent's own size, which keeps their
                // lines level.
                .child(
                    div()
                        .line_height(relative(1.))
                        .opacity(0.7)
                        .child(limit.mark()),
                )
                .child(
                    div()
                        .line_height(relative(1.))
                        .child(format!("{}%", limit.percent())),
                )
                .text_color(limit_color(*limit, now, cx))
                .into_any_element()
        })
        .collect();
    if readings.is_empty() {
        readings.push(
            Icon::new(Lucide::Gauge)
                .in_row()
                .text_color(cx.theme().muted_foreground)
                .into_any_element(),
        );
    }
    let trigger = Button::new("chat-usage")
        .ghost()
        .control()
        .px_1p5()
        .accessibility_label(label)
        .child(h_flex().gap_2().children(readings))
        .tooltip("Plan usage");
    let opener = view.clone();
    Popover::new("chat-usage-popover")
        .anchor(Anchor::TopRight)
        .trigger(trigger)
        .open(open)
        .on_open_change(move |open, _, cx| {
            let _ = opener.update(cx, |view, cx| view.set_usage_open(*open, cx));
        })
        .content(move |_, _, cx| panel.render(&view, cx))
}

/// The limits the button reads with `shown`: none that started over since it
/// was reported. One the plan lacks falls back to the fuller one.
fn shown_limits(usage: &Usage, shown: UsageShown, now: SystemTime) -> Vec<PlanLimit> {
    let limits: Vec<PlanLimit> = PlanLimit::standing(usage, now).collect();
    let is = |of: Option<PlanLimit>| limits.iter().copied().filter(move |it| Some(*it) == of);
    let picked: Vec<PlanLimit> = match shown {
        UsageShown::Session => is(PlanLimit::session(usage)).collect(),
        UsageShown::Weekly => is(PlanLimit::long(usage)).collect(),
        UsageShown::Both => limits.clone(),
        UsageShown::Fuller => Vec::new(),
    };
    if picked.is_empty() {
        fuller(&limits).into_iter().collect()
    } else {
        picked
    }
}

/// The limit nearer its end, which is the one that stops the user first; the
/// five-hour one on a tie.
fn fuller(limits: &[PlanLimit]) -> Option<PlanLimit> {
    limits.iter().copied().reduce(|fuller, limit| {
        if limit.percent() > fuller.percent() {
            limit
        } else {
            fuller
        }
    })
}

/// How alarming a limit is, by its color.
pub(in crate::chat_view) fn limit_color(
    limit: PlanLimit,
    now: SystemTime,
    cx: &gpui_kit::App,
) -> Hsla {
    if limit.percent() >= 100 {
        cx.theme().danger
    } else if limit.is_near(now) {
        cx.theme().warning
    } else {
        cx.theme().muted_foreground
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vortex_agent::UsageWindow;

    use super::*;

    #[test]
    fn a_limit_that_started_over_is_not_read_with_its_old_percent() {
        let now = SystemTime::now();
        let window = |percent, resets_at| {
            Some(UsageWindow {
                percent,
                resets_at: Some(resets_at),
            })
        };
        let usage = Usage {
            session: window(100, now - Duration::from_mins(1)),
            weekly: window(12, now + Duration::from_hours(9)),
            ..Usage::default()
        };
        for shown in UsageShown::ALL {
            let read: Vec<String> = shown_limits(&usage, shown, now)
                .into_iter()
                .map(PlanLimit::name)
                .collect();
            assert_eq!(read, ["Weekly limit"], "{shown:?}");
        }
    }
}
