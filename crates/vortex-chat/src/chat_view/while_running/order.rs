//! The order the waiting messages go in: one dragged onto another, or moved
//! from its menu, takes that one's place, and one taken back to edit comes
//! back to its own.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, SharedString, Window,
    component::{
        ActiveTheme as _,
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    },
    div,
};

use super::{Busy, ChatView, Waiting};
use crate::scale::ScaledText as _;

/// A waiting message being dragged to another place.
#[derive(Clone)]
pub(super) struct DraggedMessage {
    id: u64,
    words: SharedString,
}

impl Render for DraggedMessage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w_64()
            .truncate()
            .px_2()
            .py_0p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .text_caption()
            .child(self.words.clone())
    }
}

impl Busy {
    pub(super) fn position(&self, id: u64) -> Option<usize> {
        self.waiting.iter().position(|item| item.id == id)
    }

    /// Takes the message at `index` out to be edited; the next one sent
    /// takes its place.
    pub(super) fn take_to_edit(&mut self, index: usize) -> Option<Waiting> {
        let taken = self.waiting.remove(index)?;
        self.edited_at = Some(index);
        Some(taken)
    }

    /// Adds a message where the one being edited was, or last.
    pub(super) fn add(&mut self, waiting: Waiting) {
        let last = self.waiting.len();
        let at = self.edited_at.take().map_or(last, |at| at.min(last));
        self.waiting.insert(at, waiting);
    }

    /// The first message goes, which moves the place being edited up.
    pub(super) fn first_went(&mut self) {
        self.edited_at = self.edited_at.map(|at| at.saturating_sub(1));
    }

    fn move_to(&mut self, id: u64, to: usize) {
        let from = self.position(id).filter(|_| to < self.waiting.len());
        if let Some(moved) = from.and_then(|from| self.waiting.remove(from)) {
            self.waiting.insert(to, moved);
        }
    }
}

impl ChatView {
    /// The box was emptied, so what is sent next is no edit.
    pub(in crate::chat_view) fn drop_edited_place(&mut self) {
        self.busy.edited_at = None;
    }

    /// Has the waiting message `id` go as the `to`th.
    pub fn move_waiting(&mut self, id: u64, to: usize, cx: &mut Context<Self>) {
        self.busy.move_to(id, to);
        cx.notify();
    }

    /// `row` of the waiting message `id`, which a drag or its menu moves.
    pub(super) fn in_order<Row>(
        &self,
        row: Row,
        id: u64,
        words: &str,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement
    where
        Row: ParentElement + StatefulInteractiveElement + Styled + IntoElement + 'static,
    {
        if self.busy.waiting.len() < 2 {
            return row.into_any_element();
        }
        let at = self.busy.position(id).unwrap_or_default();
        let last = at + 1 == self.busy.waiting.len();
        let view = cx.entity().downgrade();
        let shift = move |menu: PopupMenu, words: &'static str, to: Option<usize>| {
            let view = view.clone();
            let item = PopupMenuItem::new(words).disabled(to.is_none());
            menu.item(item.on_click(move |_, _, cx| {
                let to = to.unwrap_or_default();
                let _ = view.update(cx, |view, cx| view.move_waiting(id, to, cx));
            }))
        };
        let dragged = DraggedMessage {
            id,
            words: words.to_owned().into(),
        };
        row.cursor_grab()
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .drag_over::<DraggedMessage>(|row, _, _, cx| row.border_color(cx.theme().primary))
            .on_drop(cx.listener(move |this, dragged: &DraggedMessage, _, cx| {
                if let Some(to) = this.busy.position(id) {
                    this.move_waiting(dragged.id, to, cx);
                }
            }))
            .context_menu(move |menu, _, _| {
                let menu = shift(menu, "Move up", at.checked_sub(1));
                shift(menu, "Move down", (!last).then_some(at + 1))
            })
            .into_any_element()
    }
}
