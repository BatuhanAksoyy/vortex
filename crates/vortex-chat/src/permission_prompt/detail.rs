//! What a permission card asks about: the command as typed, the lines an
//! edit changes, or the agent's plan. Each scrolls when long, so the
//! options stay in view.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, TestSupportExt, WeakEntity,
    component::{ActiveTheme, text::TextView, v_flex},
    div, px,
};
use vortex_agent::PermissionRequest;

use crate::{
    chat_view::ChatView,
    code_block::{self, Part, ROWS_IN_VIEW},
    edit_diff::{EditDiff, Tense},
    entry_view::links,
    scale::ScaledText as _,
};

const MAX_HEIGHT: f32 = 240.;
/// A plan is there to be read whole before it is agreed to.
const PLAN_MAX_HEIGHT: f32 = 420.;
/// Several files' changes are what is decided on, as a plan is.
const CHANGES_MAX_HEIGHT: f32 = 420.;
/// The lines asked about come after every row's in reading order.
const AFTER_ROWS: u64 = u32::MAX as u64;

pub(super) enum Detail {
    Text(String),
    Edit(EditDiff),
    /// Several files' changes, each under what is done to its file.
    Edits(Vec<(String, EditDiff)>),
    Plan(String),
}

impl Detail {
    /// For `request`, whose argument [`super::describe`] words as `text`.
    pub(super) fn new(request: &PermissionRequest, text: String, root: &Path) -> Self {
        if request.tool == "ExitPlanMode" {
            return Self::Plan(text);
        }
        if let Some(changes) = super::wording::changes(&request.input) {
            let listed = changes
                .into_iter()
                .map(|change| super::wording::listed(change, root));
            return Self::Edits(listed.collect());
        }
        match EditDiff::of(&request.tool, &request.input) {
            Some(diff) => Self::Edit(diff),
            None => Self::Text(text),
        }
    }

    pub(super) fn render(&self, chat: &WeakEntity<ChatView>, cx: &App) -> Option<AnyElement> {
        let theme = cx.theme();
        let panel = div()
            .id("permission-detail")
            .test_support()
            .max_h(px(MAX_HEIGHT))
            .overflow_y_scroll()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .bg(theme.background)
            .text_sm();
        match self {
            Self::Text(text) if text.is_empty() => None,
            Self::Text(text) => {
                let mono = theme.mono_font_family.clone();
                let panel = panel.aria_label(text.clone()).font_family(mono);
                Some(panel.child(text.clone()).into_any_element())
            }
            Self::Plan(text) => {
                let plan = TextView::markdown("permission-plan", text.clone());
                let plan = links::handle(plan, chat).selectable(true);
                Some(
                    panel
                        .max_h(px(PLAN_MAX_HEIGHT))
                        .child(plan)
                        .into_any_element(),
                )
            }
            Self::Edit(diff) => Some(edit(diff, cx)),
            Self::Edits(edits) => Some(several(edits, cx)),
        }
    }
}

/// Every file's change; the list scrolls past what fits, as does each box.
fn several(edits: &[(String, EditDiff)], cx: &App) -> AnyElement {
    let entries = (AFTER_ROWS..).zip(edits);
    let edits = entries.map(|(entry, (name, diff))| {
        let lines = code_block::edit_lines(diff);
        let said = format!("{name} · {}", diff.summary(Tense::ToDo));
        let shown = (!lines.is_empty())
            .then(|| code_block::render(entry, Part::AskedAmong, &lines, diff.numbered(), cx));
        v_flex()
            .id(("permission-change", entry))
            .test_support()
            .aria_label(said.clone())
            .gap_1()
            .child(div().text_sm().child(said))
            .children(shown)
    });
    v_flex()
        .id("permission-changes")
        .test_support()
        .max_h(px(CHANGES_MAX_HEIGHT))
        .overflow_y_scroll()
        .gap_2()
        .children(edits)
        .into_any_element()
}

fn edit(diff: &EditDiff, cx: &App) -> AnyElement {
    let summary = diff.summary(Tense::ToDo);
    let lines = code_block::edit_lines(diff);
    // The box is twice as tall here as in the chat.
    let scrolls = lines.len() > 2 * ROWS_IN_VIEW;
    let caption = if scrolls {
        format!("{summary}. Scroll to see all {} lines.", lines.len())
    } else {
        summary.clone()
    };
    v_flex()
        .id("permission-edit")
        .test_support()
        .aria_label(summary.clone())
        .gap_1()
        .child(
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
        .child(code_block::render(
            AFTER_ROWS,
            Part::Asked,
            &lines,
            diff.numbered(),
            cx,
        ))
        .into_any_element()
}
