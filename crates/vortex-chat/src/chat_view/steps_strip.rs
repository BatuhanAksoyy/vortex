//! The steps the agent wrote down for its work, over the composer: how many
//! are done and the one under way, and the whole list once clicked. It goes
//! by itself when all are done.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, TestSupportExt as _,
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Icon, IconName,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};
use vortex_agent::{Step, StepState};

use super::{ChatView, remote_meters::RemoteMeter};
use crate::scale::{ScaledButton as _, ScaledIcon as _, ScaledText as _};

/// The open list scrolls past this, so the chat keeps its place.
const TALLEST: f32 = 220.;

#[derive(Default)]
pub(super) struct StepsStrip {
    open: bool,
    /// The list as it was when the user put it away; it comes back once
    /// something of it changes.
    hidden: Vec<Step>,
}

impl ChatView {
    /// The steps, unless there are none left to do.
    fn steps(&self) -> Option<&[Step]> {
        let steps = self.agent.steps();
        let left = steps.iter().any(|step| step.state != StepState::Done);
        left.then_some(steps)
    }

    pub(super) fn render_steps(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let steps = self
            .steps()
            .filter(|steps| *steps != self.steps_strip.hidden)?;
        let theme = cx.theme();
        let said = SharedString::from(progress(steps));
        let open = self.steps_strip.open;
        let chevron = if open {
            Lucide::ChevronDown
        } else {
            Lucide::ChevronRight
        };
        let head = h_flex()
            .id("chat-steps-head")
            .test_support()
            .aria_label(said.clone())
            .gap_2()
            .cursor_pointer()
            .child(Icon::new(chevron).in_row())
            .child(div().flex_none().child(said))
            .children(under_way(steps).map(|step| {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.foreground)
                    .child(step.text.clone())
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.steps_strip.open = !this.steps_strip.open;
                cx.notify();
            }));
        let strip = v_flex()
            .id("chat-steps")
            .test_support()
            .mb_2()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .text_caption()
            .text_color(theme.muted_foreground)
            .child(
                h_flex()
                    .gap_2()
                    .child(head.flex_1().min_w_0())
                    .child(hide(cx)),
            )
            .children(open.then(|| list(steps, cx)));
        Some(strip.into_any_element())
    }

    pub(super) fn phone_steps(&self) -> Option<RemoteMeter> {
        let steps = self.steps()?;
        let share = done(steps) * 100 / steps.len();
        let note = |step: &Step| match step.state {
            StepState::Done => format!("✓ {}", step.text),
            StepState::Running => format!("▸ {}", step.text),
            StepState::Pending => format!("○ {}", step.text),
        };
        Some(RemoteMeter {
            name: "Steps".to_owned(),
            value: progress(steps),
            percent: u8::try_from(share).ok(),
            notes: steps.iter().map(note).collect(),
            ..RemoteMeter::default()
        })
    }
}

fn done(steps: &[Step]) -> usize {
    let done = |step: &&Step| step.state == StepState::Done;
    steps.iter().filter(done).count()
}

fn progress(steps: &[Step]) -> String {
    format!("{} of {} steps done", done(steps), steps.len())
}

fn under_way(steps: &[Step]) -> Option<&Step> {
    steps.iter().find(|step| step.state == StepState::Running)
}

fn hide(cx: &Context<ChatView>) -> Button {
    Button::new("chat-steps-hide")
        .ghost()
        .control_icon(IconName::Close)
        .tooltip("Hide until a step changes")
        .on_click(cx.listener(|this, _, _, cx| {
            this.steps_strip.hidden = this.agent.steps().to_vec();
            cx.notify();
        }))
}

fn list(steps: &[Step], cx: &Context<ChatView>) -> impl IntoElement + use<> {
    v_flex()
        .id("chat-steps-list")
        .test_support()
        .max_h(px(TALLEST))
        .overflow_y_scroll()
        .pt_1()
        .gap_1()
        .children(steps.iter().map(|step| row(step, cx)))
}

fn row(step: &Step, cx: &Context<ChatView>) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (icon, color) = match step.state {
        StepState::Done => (Lucide::Check, theme.success),
        StepState::Running => (Lucide::ArrowRight, theme.foreground),
        StepState::Pending => (Lucide::Circle, theme.muted_foreground),
    };
    h_flex()
        .gap_2()
        .items_start()
        .child(Icon::new(icon).in_row().flex_none().text_color(color))
        .child(
            div()
                .min_w_0()
                .when(step.state == StepState::Running, |text| {
                    text.text_color(theme.foreground)
                })
                .child(step.text.clone()),
        )
}
