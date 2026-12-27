//! The list of the subagents view, and where it stands: left of the subagent
//! picked, or above it where the view stands beside the chat.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, Global, Pixels, SharedString, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme,
        button::{Button, ButtonVariants},
        h_flex,
        resizable::{ResizableState, h_resizable, resizable_panel, v_resizable},
        v_flex,
    },
    div, px,
};

use super::{AgentsDialog, CORNER_ROOM, ChatView, Page, tree::Row};
use crate::{
    scale::{ScaledButton as _, ScaledText as _},
    subagent_view::{self, small_dot},
    transcript::EntryId,
};

const LIST_WIDTH: f32 = 260.;
/// The list's share of a narrow chat, until the user sizes it.
const LIST_SHARE: f32 = 0.36;
const LIST_MIN_WIDTH: f32 = 140.;
const DETAIL_MIN_WIDTH: f32 = 200.;
/// The list's height above the subagent picked, beside the chat.
const LIST_HEIGHT: f32 = 220.;
const LIST_MIN_HEIGHT: f32 = 80.;
/// The list's width as the user last sized it, in any chat.
struct ListWidth(Pixels);

impl Global for ListWidth {}

/// The list above the subagent picked, where there is no room beside it.
pub fn stacked(list: AnyElement, detail: Option<AnyElement>) -> impl IntoElement + use<> {
    v_resizable("chat-agents-stack")
        .child(
            resizable_panel()
                .size(px(LIST_HEIGHT))
                .fixed()
                .size_range(px(LIST_MIN_HEIGHT)..Pixels::MAX)
                .child(list),
        )
        .child(
            resizable_panel()
                .size_range(px(LIST_MIN_HEIGHT)..Pixels::MAX)
                .children(detail),
        )
}

pub fn panels(
    list: AnyElement,
    detail: Option<AnyElement>,
    chat: &ChatView,
    cx: &App,
) -> impl IntoElement + use<> {
    let room = chat.transcript_width.get().0;
    let usual = room.map_or(px(LIST_WIDTH), |room| px(LIST_WIDTH).min(room * LIST_SHARE));
    let width = cx.try_global::<ListWidth>().map_or(usual, |kept| kept.0);
    h_resizable("chat-agents-panels")
        .child(
            resizable_panel()
                .size(width.max(px(LIST_MIN_WIDTH)))
                .fixed()
                .size_range(px(LIST_MIN_WIDTH)..Pixels::MAX)
                .child(list),
        )
        .child(
            resizable_panel()
                .size_range(px(DETAIL_MIN_WIDTH)..Pixels::MAX)
                .children(detail),
        )
        .on_resize(
            |state: &Entity<ResizableState>, _: &mut Window, cx: &mut App| {
                if let Some(width) = state.read(cx).sizes().first().copied() {
                    cx.set_global(ListWidth(width));
                }
            },
        )
}

pub fn list(
    rows: Vec<AnyElement>,
    summary: String,
    (beside, has_kinds): (bool, bool),
    cx: &Context<AgentsDialog>,
) -> AnyElement {
    let theme = cx.theme();
    let title = v_flex().flex_1().min_w_0().child("Subagents").child(
        div()
            .id("chat-agents-summary")
            .test_support()
            .aria_label(SharedString::from(summary.clone()))
            .truncate()
            .text_caption()
            .text_color(theme.muted_foreground)
            .child(summary),
    );
    let map = Button::new("chat-agents-map-show")
        .ghost()
        .row_icon(Lucide::Network)
        .tooltip("Show the agent map")
        .on_click(cx.listener(|this, _, window, cx| this.go(Page::Map, window, cx)));
    let kinds = Button::new("chat-agent-types-show")
        .ghost()
        .row_icon(Lucide::ListTree)
        .tooltip("Show the subagent types")
        .on_click(cx.listener(|this, _, window, cx| this.show_types(window, cx)));
    v_flex()
        .id("chat-agents-list")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| this.hold(*hovered, cx)))
        .p_2()
        .gap_1()
        .child(
            h_flex()
                .gap_1()
                .pl_1p5()
                // The view's corner is over the list when nothing is right of it.
                .when(beside, |this| this.pr(CORNER_ROOM))
                .child(title)
                .when(has_kinds, |this| this.child(kinds))
                .child(map),
        )
        .children(rows)
        .into_any_element()
}

pub fn list_row(row: Row, selected: Option<EntryId>, cx: &Context<AgentsDialog>) -> AnyElement {
    let theme = cx.theme();
    let Row { agent, depth } = row;
    let id = agent.id;
    let indents = (0..depth).map(|_| {
        // A line down from each one it is below.
        div()
            .flex_none()
            .self_stretch()
            .w_3()
            .ml_1()
            .border_l_1()
            .border_color(theme.border)
    });
    h_flex()
        .id(SharedString::from(format!("chat-agent-{id}")))
        .test_support()
        .aria_label(SharedString::from(agent.description.clone()))
        .items_start()
        .gap_2()
        .px_1p5()
        .py_1()
        .rounded(theme.radius)
        .cursor_pointer()
        .when(selected == Some(id), |this| this.bg(theme.secondary))
        .hover(|style| style.bg(theme.secondary))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.show(id, cx);
        }))
        .children(indents)
        .child(small_dot(agent, cx))
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .child(div().truncate().child(agent.description.clone()))
                .child(
                    div()
                        .text_caption()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(subagent_view::status(agent)),
                ),
        )
        .into_any_element()
}
