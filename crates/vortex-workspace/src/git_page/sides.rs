//! The list side of the page: the changes over the history. The changes
//! get the height they need and the history the rest, until the user drags
//! the line between them.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, DragMoveEvent, Empty, Render, TestSupportExt, Window, component::ActiveTheme as _,
    div, px, rems,
};

use super::GitPage;
use crate::side_panel::{Split, SplitMoved};

/// The history's heading alone, which leaves the changes the room.
const HISTORY_LEAST: f32 = 32.;
/// Its heading and three commits.
const HISTORY_ROOM_REMS: f32 = 10.;
/// The branch, the message box and a few changes: the history gives way to
/// them down to its heading.
const CHANGES_LEAST: f32 = 300.;
/// How much sooner a long list of changes gives way than the history does.
const CHANGES_YIELD: f32 = 100.;
/// What of the line can be grabbed.
const GRIP: f32 = 6.;

/// The line between the two, while it is dragged.
struct Dragged;

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl GitPage {
    pub(super) fn render_sides(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let kept = self.kept_splits.get(Split::History);
        let folded = self.history_folded;
        let changes = div()
            .flex()
            .flex_col()
            .min_h(px(CHANGES_LEAST))
            .child(self.render_changes(cx))
            .map(|side| {
                if folded || kept.is_some() {
                    side.flex_1()
                } else {
                    side.flex_initial().flex_shrink(CHANGES_YIELD)
                }
            });
        let history = div()
            .relative()
            .flex()
            .flex_col()
            .child(self.render_history(cx))
            .map(|side| match (folded, kept) {
                (true, _) => side.flex_none(),
                (false, Some(height)) => side
                    .flex_initial()
                    .flex_basis(px(height))
                    .min_h(px(HISTORY_LEAST)),
                (false, None) => side
                    .flex_grow_1()
                    .flex_shrink_1()
                    .flex_basis(rems(HISTORY_ROOM_REMS))
                    // Not as tall as all its commits, which would push the
                    // changes away.
                    .min_h(px(HISTORY_LEAST)),
            })
            .when(!folded, |side| side.child(grip(cx)));
        div()
            .id("git-sides")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(cx.theme().border)
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Dragged>, _, cx| {
                let height = f32::from(event.bounds.bottom() - event.event.position.y);
                let most = f32::from(event.bounds.size.height) - CHANGES_LEAST;
                let height = height.min(most).max(HISTORY_LEAST);
                this.kept_splits.set(Split::History, height);
                cx.emit(SplitMoved(Split::History, height));
                cx.notify();
            }))
            .child(changes)
            .child(history)
    }
}

fn grip(cx: &Context<GitPage>) -> impl IntoElement + use<> {
    let hover = cx.theme().primary.opacity(0.4);
    div()
        .id("git-sides-grip")
        .test_support()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(GRIP))
        .cursor_row_resize()
        .hover(move |style| style.bg(hover))
        .on_drag(Dragged, |_, _, _, cx| cx.new(|_| Dragged))
}
