//! The bar over the transcript: the account the agent is signed in with, how
//! much of the subscription's usage is spent, and what else sits there. The
//! conversation's name and project are in the chat's tab.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context,
    component::{ActiveTheme, h_flex},
    div,
};

mod customize;
mod usage;

use usage::{Shown, ThisChat, UsageTimes, usage_meter};
pub(in crate::chat_view) use usage::{level_color, long_name};

use super::{ChatView, StripPanel};
use crate::{look::Spot, tool_format, transcript::Entry};

impl ChatView {
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            // In a narrow chat the buttons wrap rather than run out of the
            // window.
            .flex_wrap()
            .gap_1()
            .justify_end()
            .pl_5()
            .pr_3()
            .py_1p5()
            .border_b_1()
            .border_color(theme.border)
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
}
