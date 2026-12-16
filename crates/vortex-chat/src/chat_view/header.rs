//! The title bar: the conversation's name, the account the agent is signed
//! in with, and how much of the subscription's usage is spent.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, TestSupportExt,
    component::{
        ActiveTheme, Icon,
        button::{Button, ButtonVariants},
        h_flex,
    },
    div, px,
};

mod customize;
mod usage;

use usage::{Shown, ThisChat, UsageTimes, usage_meter};
pub(in crate::chat_view) use usage::{level_color, long_name};

use super::{ChatView, StripPanel};
use crate::{
    look::Spot,
    scale::{ScaledButton as _, ScaledIcon as _},
    tool_format,
    transcript::Entry,
};

/// The conversation's title keeps this much of the header; the buttons wrap
/// under it before it gets less.
const TITLE_LEAST: f32 = 96.;

impl ChatView {
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let title = self.title().unwrap_or("New conversation").to_owned();
        h_flex()
            // In a narrow chat the buttons move under the title, rather than
            // squeeze it to nothing or run out of the window.
            .flex_wrap()
            .gap_1()
            // So the project's icon starts where the transcript does.
            .pl_5()
            .pr_3()
            .py_1p5()
            .border_b_1()
            .border_color(theme.border)
            .child(self.project_button(cx))
            .child(
                div().flex_1().min_w(px(TITLE_LEAST)).child(
                    h_flex()
                        .id("chat-title")
                        .test_support()
                        .aria_label(gpui_kit::SharedString::from(format!(
                            "Conversation: {title}"
                        )))
                        .max_w_full()
                        .gap_1()
                        .px_1()
                        .rounded(theme.radius)
                        .cursor_pointer()
                        .hover(|style| style.bg(gpui_kit::black().opacity(0.08)))
                        .tooltip(|window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new("Switch conversation")
                                .build(window, cx)
                        })
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(super::ChatEvent::PickConversation);
                        }))
                        .child(div().min_w_0().truncate().child(title))
                        .child(
                            Icon::new(gpui_kit::assets::IconName::ChevronDown)
                                .in_row()
                                .text_color(theme.muted_foreground),
                        ),
                ),
            )
            .child(self.render_spot(Spot::Top, cx))
            .child(Self::customize_button(cx))
    }

    fn usage_element(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        // A row that shrinks under a long title squeezes a flexible meter
        // until its percent is clipped; the meter keeps its own width.
        div()
            .flex_none()
            .child(usage_meter(
                self.agent.usage(),
                UsageTimes {
                    updated: self.agent.usage_updated_at(),
                    refused_until: self.usage_refused_until(cx),
                    this_chat: self.this_chat(cx),
                },
                Shown {
                    open: self.is_open(StripPanel::Usage),
                },
                cx.entity().downgrade(),
                cx,
            ))
            .into_any_element()
    }
}

impl ChatView {
    /// What this chat did with the plan, for the usage panel.
    fn this_chat(&self, cx: &Context<Self>) -> ThisChat {
        let mut files = std::collections::HashSet::new();
        for row in 0..self.transcript.len() {
            let Some((_, Entry::Tool { call, result })) = self.transcript.entry(row) else {
                continue;
            };
            let done = result.as_ref().is_some_and(|result| !result.is_error);
            let path = call.input["file_path"]
                .as_str()
                .or(call.input["path"].as_str());
            if done && tool_format::edit_diff(&call.name, &call.input).is_some() {
                files.extend(path);
            }
        }
        ThisChat {
            share: crate::usage_share::share(cx, &self.share_key(), cx.entity_id()),
            turns: self.transcript.turns(),
            tokens: self.agent.spent(),
            files: files.len(),
        }
    }

    /// The folder the agent works in, which opens the projects page.
    fn project_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let name = self.cwd.file_name().unwrap_or(self.cwd.as_os_str());
        Button::new("chat-project")
            .ghost()
            .control_fitted(
                gpui_kit::assets::IconName::FolderOpen,
                name.to_string_lossy().into_owned(),
                self.fit.is_compact(),
            )
            .flex_none()
            .tooltip(self.cwd.display().to_string())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(super::ChatEvent::PickProject)))
    }
}
