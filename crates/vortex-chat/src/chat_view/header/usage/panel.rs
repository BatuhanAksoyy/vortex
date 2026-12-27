//! The panel the usage button opens: each limit with how full it is and when
//! it starts over, and ways on once one is nearly used up.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, SharedString, TestSupportExt, WeakEntity, Window,
    component::{
        ActiveTheme, Disableable, Sizable, button::Button, h_flex, tooltip::Tooltip, v_flex,
    },
    div, px, relative,
};
use vortex_agent::Usage;

use super::limit_color;
use crate::{
    agent_state::tokens,
    backends::title,
    chat_view::ChatView,
    clock,
    plan_limits::{NEAR, PlanLimit},
    scale::ScaledText as _,
};

const WIDTH: f32 = 280.;
const BAR_HEIGHT: f32 = 6.;

/// What the panel tells, copied out of the view each render.
#[derive(Clone)]
pub(in crate::chat_view::header) struct UsagePanel {
    pub(in crate::chat_view::header) usage: Usage,
    /// The plan's own name, once the agent said it.
    pub(in crate::chat_view::header) plan: Option<String>,
    /// The harness, where it tells nothing of a plan's limits.
    pub(in crate::chat_view::header) unreported_by: Option<&'static str>,
    pub(in crate::chat_view::header) updated: Option<SystemTime>,
    /// Until when asking for fresh numbers is refused.
    pub(in crate::chat_view::header) refused_until: Option<SystemTime>,
    pub(in crate::chat_view::header) this_chat: ThisChat,
    pub(in crate::chat_view::header) offers: Offers,
}

/// What this chat did: about how much of the five-hour limit it used, and
/// what for.
#[derive(Clone, Copy)]
pub(in crate::chat_view::header) struct ThisChat {
    pub(in crate::chat_view::header) share: Option<u8>,
    pub(in crate::chat_view::header) turns: usize,
    pub(in crate::chat_view::header) tokens: Option<vortex_agent::SpentTokens>,
    pub(in crate::chat_view::header) files: usize,
}

/// Where else the conversation can go on.
#[derive(Clone, Default)]
pub(in crate::chat_view::header) struct Offers {
    pub(in crate::chat_view::header) accounts: bool,
    /// Another harness, and its account.
    pub(in crate::chat_view::header) harness: Option<(&'static str, Option<String>)>,
    /// A turn runs, which moving would cut off.
    pub(in crate::chat_view::header) busy: bool,
}

impl UsagePanel {
    pub(super) fn render(&self, view: &WeakEntity<ChatView>, cx: &App) -> impl IntoElement + use<> {
        let now = SystemTime::now();
        let limits: Vec<PlanLimit> = PlanLimit::all(&self.usage).collect();
        let near = limits
            .iter()
            .any(|limit| !limit.window.is_over(now) && limit.percent() >= NEAR);
        let muted = cx.theme().muted_foreground;
        v_flex()
            .id("chat-usage-panel")
            .test_support()
            .w(px(WIDTH))
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child("Plan usage")
                    .children(
                        self.plan
                            .clone()
                            .map(|plan| div().text_caption().text_color(muted).child(plan)),
                    ),
            )
            .when(limits.is_empty(), |this| this.child(self.nothing_known(cx)))
            .children(limits.into_iter().map(|limit| {
                // Only the five-hour limit is counted by chat.
                let here = (Some(limit) == PlanLimit::session(&self.usage))
                    .then_some(self.this_chat.share)
                    .flatten();
                limit_row(limit, here, now, cx)
            }))
            .child(self.this_chat.render(cx))
            .when(near, |this| this.children(self.offers.render(view)))
            .children(self.times(now, cx))
    }

    fn nothing_known(&self, cx: &App) -> impl IntoElement + use<> {
        let text = match self.unreported_by {
            Some(agent) => format!("{} doesn't report plan limits.", title(agent)),
            None => "No usage reported for this account yet.".to_owned(),
        };
        div()
            .id("chat-usage-empty")
            .test_support()
            .aria_label(SharedString::from(text.clone()))
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(text)
    }

    /// When the numbers are from, and why no newer ones come.
    fn times(&self, now: SystemTime, cx: &App) -> impl Iterator<Item = gpui_kit::AnyElement> {
        let theme = cx.theme();
        let updated = self.updated.map(|at| {
            let text = format!("Updated {}", clock::reset_label(at, now));
            div()
                .id("chat-usage-updated")
                .test_support()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(text)
                .into_any_element()
        });
        let refused = self.refused_until.map(|until| {
            let text = format!(
                "This account's usage is not being given right now, as it was asked for too \
                 often. Vortex asks again at {}; replies keep it current meanwhile.",
                clock::reset_label(until, now)
            );
            div()
                .id("chat-usage-refused")
                .test_support()
                .text_caption()
                .text_color(theme.warning)
                .child(text)
                .into_any_element()
        });
        [updated, refused].into_iter().flatten()
    }
}

/// A limit's bar; `here`, this chat's part of it, shows at its end in the
/// accent color, after what the account used elsewhere.
fn limit_row(
    limit: PlanLimit,
    here: Option<u8>,
    now: SystemTime,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let over = limit.window.is_over(now);
    let here = here.filter(|_| !over).map(|here| here.min(limit.percent()));
    let split = here.map(|here| {
        let elsewhere = limit.percent() - here;
        format!("About {here}% in this session, {elsewhere}% elsewhere")
    });
    let ends = limit.runs_out(now).map(|at| {
        format!(
            "At this pace it runs out around {}.",
            clock::around(at, now)
        )
    });
    let line = |id: &'static str, text: String, color| {
        div()
            .id(id)
            .test_support()
            .aria_label(SharedString::from(text.clone()))
            .text_caption()
            .text_color(color)
            .child(text)
    };
    v_flex()
        .gap_1()
        .text_sm()
        .child(
            h_flex()
                .justify_between()
                .child(limit.name())
                .when(!over, |this| {
                    this.child(
                        div()
                            .text_color(limit_color(limit, now, cx))
                            .child(format!("{}% used", limit.percent())),
                    )
                }),
        )
        .child(bar(limit, here, now, cx))
        .children(ends.map(|text| line("chat-usage-pace", text, theme.warning)))
        .children(split.map(|text| line("chat-usage-split", text, theme.muted_foreground)))
        .children(
            limit
                .resets(now)
                .map(|text| line("chat-usage-resets", text, theme.muted_foreground)),
        )
}

/// The bar itself, with a mark where an even use of the limit would be.
fn bar(limit: PlanLimit, here: Option<u8>, now: SystemTime, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let part = |percent: u8| relative(f32::from(percent) / 100.);
    let used = if limit.window.is_over(now) {
        0
    } else {
        limit.percent()
    };
    let elsewhere = used - here.unwrap_or(0);
    let track = h_flex()
        .h(px(BAR_HEIGHT))
        .w_full()
        .overflow_hidden()
        .rounded_full()
        .bg(theme.muted)
        .child(
            div()
                .flex_none()
                .h_full()
                .bg(limit_color(limit, now, cx))
                .w(part(elsewhere)),
        )
        .children(here.map(|here| div().flex_none().h_full().bg(theme.primary).w(part(here))));
    let mark = limit.even_pace(now).map(|even| {
        div()
            .absolute()
            .top(px(-2.))
            .left(part(even))
            .w(px(2.))
            .h(px(BAR_HEIGHT + 4.))
            .bg(theme.foreground)
    });
    div()
        .id(SharedString::from(format!(
            "chat-usage-bar-{}",
            limit.mark()
        )))
        .relative()
        .child(track)
        .when(mark.is_some(), |this| {
            this.tooltip(|window, cx| {
                Tooltip::new("The mark is where an even use would be now").build(window, cx)
            })
        })
        .children(mark)
}

impl ThisChat {
    /// The chat's turns, tokens and changed files, which are what used its
    /// part of the plan.
    fn render(self, cx: &App) -> impl IntoElement + use<> {
        let plural = |count: usize, one: &str| {
            if count == 1 {
                format!("1 {one}")
            } else {
                format!("{count} {one}s")
            }
        };
        let mut parts = vec![plural(self.turns, "message")];
        parts.extend(self.tokens.map(|spent| {
            let (fresh, cached) = (tokens(spent.fresh()), tokens(spent.cached));
            format!("{fresh} new tokens, {cached} read from cache")
        }));
        parts.push(format!("{} changed", plural(self.files, "file")));
        v_flex()
            .id("chat-usage-this-chat")
            .test_support()
            .gap_0p5()
            .text_sm()
            .child("This session")
            .child(
                div()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(parts.join(" · ")),
            )
    }
}

impl Offers {
    /// The buttons, while there is anywhere to go.
    fn render(&self, view: &WeakEntity<ChatView>) -> Option<impl IntoElement + use<>> {
        let accounts = self.accounts.then(|| switch_button(view.clone()));
        let harness = self.harness.clone();
        let harness = harness.map(|to| continue_button(to, self.busy, view.clone()));
        let buttons: Vec<Button> = accounts.into_iter().chain(harness).collect();
        (!buttons.is_empty()).then(|| h_flex().flex_wrap().gap_2().children(buttons))
    }
}

fn switch_button(view: WeakEntity<ChatView>) -> Button {
    let open = |view: &mut ChatView, cx: &mut Context<ChatView>| {
        view.set_usage_open(false, cx);
        view.set_accounts_open(true, cx);
    };
    Button::new("chat-usage-switch")
        .small()
        .label("Switch account")
        .on_click(move |_, _, cx| {
            let _ = view.update(cx, open);
        })
}

/// Goes on in another harness, on its account; not while the agent is `busy`.
fn continue_button(
    (agent, account): (&'static str, Option<String>),
    busy: bool,
    view: WeakEntity<ChatView>,
) -> Button {
    let go = move |view: &mut ChatView, window: &mut Window, cx: &mut Context<ChatView>| {
        view.set_usage_open(false, cx);
        view.continue_with(agent, account.clone(), window, cx);
    };
    Button::new("chat-usage-continue")
        .small()
        .label(format!("Continue in {}", title(agent)))
        .disabled(busy)
        .when(busy, |button| {
            button.tooltip("Switch when the agent has finished")
        })
        .on_click(move |_, window, cx| {
            let _ = view.update(cx, |view, cx| go(view, window, cx));
        })
}
