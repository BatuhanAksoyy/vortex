//! The bar over the transcript: the account the agent is signed in with, how
//! much of the subscription's usage is spent, and what else sits there. The
//! conversation's name and project are in the chat's tab.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    Context,
    component::{ActiveTheme, h_flex},
    div,
};
use vortex_agent::AgentEvent;

mod customize;
mod usage;

pub(in crate::chat_view) use usage::limit_color;
use usage::{Offers, ThisChat, UsagePanel, usage_meter};

use super::{ChatEvent, ChatView, StripPanel};
use crate::{
    edit_diff::is_edit,
    look::Spot,
    scale::BAR_HEIGHT,
    transcript::{Entry, Status},
};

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
            .min_h(BAR_HEIGHT)
            .py_0p5()
            .border_b_1()
            .border_color(theme.border)
            .child(self.render_spot(Spot::Top, cx))
            .child(self.customize_button(cx))
    }

    fn usage_element(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        // A row that shrinks under a long title squeezes a flexible meter
        // until its percent is clipped; the meter keeps its own width.
        div()
            .flex_none()
            .child(usage_meter(
                self.usage_panel(cx),
                self.is_open(StripPanel::Usage),
                cx.entity().downgrade(),
                cx,
            ))
            .into_any_element()
    }
}

impl ChatView {
    /// Says which file a tool made for it has edited.
    pub(super) fn tell_edit(&self, event: &AgentEvent, cx: &mut Context<Self>) {
        if let AgentEvent::ToolResult {
            id,
            is_error: false,
            ..
        } = event
            && let Some(file) = self.transcript.file_edited_by(id)
        {
            cx.emit(ChatEvent::FileEdited(self.cwd.join(file)));
        }
    }

    fn usage_panel(&self, cx: &Context<Self>) -> UsagePanel {
        let agent = self.backend.name();
        UsagePanel {
            usage: self.agent.usage(),
            plan: self.plan(cx),
            unreported_by: (!self.backend.reports_usage()).then_some(agent),
            updated: self.agent.usage_updated_at(),
            refused_until: self.usage_refused_until(cx),
            this_chat: self.this_chat(cx),
            offers: Offers {
                accounts: self.has_added_accounts(cx),
                harness: self.other_harness(SystemTime::now(), cx),
                busy: self.status() == Status::Running,
            },
        }
    }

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
            if done && is_edit(&call.name) {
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
