//! Moving through the transcript: its scrollbar, which stands for the whole
//! conversation though only the rows near the view were ever laid out, and
//! the keys that go a page, to either end or between the user's messages.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{
    Action, Bounds, Context, Focusable as _, Hsla, ListOffset, Pixels, Point, Size, Task, Window,
    actions,
    component::{
        input::{MoveToEnd, MoveToStart},
        message_scroller::MessageScrollerState,
        scroll::ScrollbarHandle,
    },
    point, px, size,
};

use super::ChatView;
use crate::{
    spinner,
    transcript::{Entry, EntryId, Status},
};

actions!(
    chat,
    [
        /// Scrolls the conversation up by a page.
        PageUp,
        /// Scrolls the conversation down by a page.
        PageDown,
        /// Goes to the conversation's start.
        GoToStart,
        /// Goes to the conversation's end.
        GoToEnd,
        /// Goes to the message the user sent before the one in view.
        PreviousMessage,
        /// Goes to the message the user sent after the one in view.
        NextMessage,
    ]
);

/// What a row is taken to measure while none was laid out.
const ROW_GUESS: Pixels = px(48.);
const SPINNER_ROW: Pixels = px(28.);
/// The part of the view a page goes by, so some of it stays to read on from.
const PAGE: f32 = 0.9;
const FLASH: Duration = Duration::from_millis(1200);

/// The transcript as its scrollbar sees it. A row not laid out yet counts
/// for as much as the others do on average.
#[derive(Clone, Default)]
pub(super) struct TranscriptBar(Rc<RefCell<Bar>>);

#[derive(Default)]
struct Bar {
    viewport: Bounds<Pixels>,
    heights: Vec<Pixels>,
    /// How far the view's top is from the transcript's.
    offset: Pixels,
    /// Where the scrollbar was dragged to, until the list follows.
    asked: Option<Pixels>,
    /// While dragged the heights stay as they were, or the thumb would slip
    /// from under the pointer as rows are laid out.
    dragged: bool,
}

impl Bar {
    fn total(&self) -> Pixels {
        self.heights.iter().copied().sum()
    }

    fn last_offset(&self) -> Pixels {
        (self.total() - self.viewport.size.height).max(px(0.))
    }

    /// The row at `offset`, and how far into it that is.
    fn row_at(&self, offset: Pixels) -> ListOffset {
        let mut within = offset;
        for (item_ix, height) in self.heights.iter().enumerate() {
            if within < *height {
                return ListOffset {
                    item_ix,
                    offset_in_item: within,
                };
            }
            within -= *height;
        }
        ListOffset {
            item_ix: self.heights.len().saturating_sub(1),
            offset_in_item: px(0.),
        }
    }
}

impl TranscriptBar {
    pub(super) fn set_viewport(&self, viewport: Bounds<Pixels>) {
        self.0.borrow_mut().viewport = viewport;
    }
}

impl ScrollbarHandle for TranscriptBar {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().viewport
    }

    fn offset(&self) -> Point<Pixels> {
        point(px(0.), -self.0.borrow().offset)
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let mut bar = self.0.borrow_mut();
        let asked = (-offset.y).clamp(px(0.), bar.last_offset());
        bar.offset = asked;
        bar.asked = Some(asked);
    }

    fn content_size(&self) -> Size<Pixels> {
        let bar = self.0.borrow();
        size(bar.viewport.size.width, bar.total())
    }

    fn start_drag(&self) {
        self.0.borrow_mut().dragged = true;
    }

    fn end_drag(&self) {
        self.0.borrow_mut().dragged = false;
    }
}

#[derive(Default)]
pub(super) struct Scroll {
    pub(super) bar: TranscriptBar,
    /// How much of a page up is left, from the end of the row at the view's
    /// top, which has to be laid out to go on.
    rest_up: Option<Pixels>,
    /// The message just gone to, marked for a moment.
    flashed: Option<(EntryId, Task<()>)>,
}

impl ChatView {
    /// Moves the list where the scrollbar was dragged, and the scrollbar
    /// where the list is.
    pub(super) fn sync_scrollbar(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.move_up_rest(window, cx);
        let asked = {
            let mut bar = self.scroll.bar.0.borrow_mut();
            let asked = bar.asked.take();
            asked.map(|asked| (asked < bar.last_offset()).then(|| bar.row_at(asked)))
        };
        match asked {
            Some(Some(row)) => self.go_to_offset(row, cx),
            Some(None) => self.scroll_to_latest(cx),
            None => {}
        }
        let mut bar = self.scroll.bar.0.borrow_mut();
        if bar.dragged {
            return;
        }
        bar.heights = self.row_heights(cx);
        let scroller = self.scroller.read(cx);
        let top = scroller.logical_scroll_top();
        let above: Pixels = bar.heights.iter().take(top.item_ix).copied().sum();
        let last = bar.last_offset();
        bar.offset = if scroller.is_scrolled_up() {
            (above + top.offset_in_item).min(last)
        } else {
            last
        };
    }

    fn row_heights(&self, cx: &Context<Self>) -> Vec<Pixels> {
        let rows = self.scroller.read(cx).item_count();
        let laid_out: Vec<Option<Pixels>> = (0..rows).map(|row| self.row_height(row)).collect();
        let known: Vec<Pixels> = laid_out.iter().copied().flatten().collect();
        // The spinner's row is no entry.
        let entries = u16::try_from(known.len().saturating_sub(1)).unwrap_or(u16::MAX);
        let guess = if entries == 0 {
            ROW_GUESS
        } else {
            known.iter().copied().sum::<Pixels>() / f32::from(entries)
        };
        laid_out
            .into_iter()
            .map(|height| height.unwrap_or(guess))
            .collect()
    }

    /// The height `row` was last laid out with; the spinner's row has one
    /// always.
    fn row_height(&self, row: usize) -> Option<Pixels> {
        match self.transcript.entry(row) {
            Some((id, _)) => self.geometry.height(id),
            None if self.status() == Status::Running => Some(SPINNER_ROW),
            None => Some(px(0.)),
        }
    }

    fn go_to_offset(&self, offset: ListOffset, cx: &mut Context<Self>) {
        self.scroller
            .update(cx, |scroller, cx| scroller.scroll_to_offset(offset, cx));
        cx.notify();
    }

    fn page(&self) -> Pixels {
        self.scroll.bar.0.borrow().viewport.size.height * PAGE
    }

    pub fn page_up(&mut self, cx: &mut Context<Self>) {
        self.move_up(self.page(), cx);
    }

    /// Goes up by `rest`. A row above that was never laid out is shown
    /// first, and the rest gone once its height is known.
    fn move_up(&mut self, mut rest: Pixels, cx: &mut Context<Self>) {
        let top = self.scroller.read(cx).logical_scroll_top();
        let (mut row, mut within) = (top.item_ix, top.offset_in_item);
        while within < rest && row > 0 {
            rest -= within;
            row -= 1;
            within = self.row_height(row).unwrap_or_else(|| {
                self.scroll.rest_up = Some(rest);
                rest
            });
        }
        let offset = ListOffset {
            item_ix: row,
            offset_in_item: (within - rest).max(px(0.)),
        };
        self.go_to_offset(offset, cx);
    }

    /// Goes the rest of a page up, once the row at the view's top was laid
    /// out for it.
    fn move_up_rest(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(rest) = self.scroll.rest_up else {
            return;
        };
        let row = self.scroller.read(cx).logical_scroll_top().item_ix;
        let Some(height) = self.row_height(row) else {
            window.request_animation_frame();
            return;
        };
        self.scroll.rest_up = None;
        if height > rest {
            self.move_down(height - rest, cx);
        } else {
            self.move_up(rest - height, cx);
        }
    }

    pub fn page_down(&mut self, cx: &mut Context<Self>) {
        self.move_down(self.page(), cx);
    }

    /// Goes down by `rest`, no further than the end. The rows in view have
    /// their heights.
    fn move_down(&self, rest: Pixels, cx: &mut Context<Self>) {
        let heights = self.row_heights(cx);
        let top = self.scroller.read(cx).logical_scroll_top();
        let below: Pixels = heights.iter().skip(top.item_ix).copied().sum();
        let view = self.scroll.bar.0.borrow().viewport.size.height;
        let mut within = top.offset_in_item + rest;
        if within + view >= below {
            self.scroll_to_latest(cx);
            cx.notify();
            return;
        }
        let mut item_ix = top.item_ix;
        while let Some(height) = heights.get(item_ix).filter(|height| within >= **height) {
            within -= *height;
            item_ix += 1;
        }
        let offset = ListOffset {
            item_ix,
            offset_in_item: within,
        };
        self.go_to_offset(offset, cx);
    }

    pub fn go_to_start(&mut self, cx: &mut Context<Self>) {
        self.go_to_offset(ListOffset::default(), cx);
    }

    pub fn go_to_end(&mut self, cx: &mut Context<Self>) {
        self.scroll_to_latest(cx);
        cx.notify();
    }

    /// Goes to the start of the last message the user sent above the view's
    /// top edge.
    pub fn previous_message(&mut self, cx: &mut Context<Self>) {
        let top = self.scroller.read(cx).logical_scroll_top();
        let above = top.item_ix + usize::from(top.offset_in_item > px(0.));
        let rows = (0..above.min(self.transcript.len())).rev();
        if let Some(row) = self.first_sent(rows) {
            self.show_message(row, cx);
        }
    }

    /// Goes to the next message the user sent, or past the last one to the
    /// conversation's end.
    pub fn next_message(&mut self, cx: &mut Context<Self>) {
        let top = self.scroller.read(cx).logical_scroll_top();
        match self.first_sent(top.item_ix + 1..self.transcript.len()) {
            Some(row) if self.scroller.read(cx).is_scrolled_up() => self.show_message(row, cx),
            _ => self.go_to_end(cx),
        }
    }

    fn first_sent(&self, mut rows: impl Iterator<Item = usize>) -> Option<usize> {
        rows.find(|row| matches!(self.transcript.entry(*row), Some((_, Entry::User(_)))))
    }

    /// Shows the message at `row`, marked for a moment.
    fn show_message(&mut self, row: usize, cx: &mut Context<Self>) {
        let start = ListOffset {
            item_ix: row,
            offset_in_item: px(0.),
        };
        self.go_to_offset(start, cx);
        let Some((id, _)) = self.transcript.entry(row) else {
            return;
        };
        let fade = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH).await;
            let _ = this.update(cx, |this, cx| {
                this.scroll.flashed = None;
                cx.notify();
            });
        });
        self.scroll.flashed = Some((id, fade));
    }

    /// The color entry `id` is marked in while it was just gone to.
    pub(super) fn flash(&self, id: EntryId, cx: &gpui_kit::App) -> Option<Hsla> {
        let (flashed, _) = self.scroll.flashed.as_ref()?;
        (*flashed == id).then(|| spinner::accent(cx).opacity(0.3))
    }

    /// Goes to an end of the conversation, unless a message is being
    /// written: there the same keys go to an end of the text.
    pub(super) fn on_go_to(&mut self, end: bool, window: &mut Window, cx: &mut Context<Self>) {
        let writing = self.composer.read(cx).focus_handle(cx).is_focused(window);
        if writing && !self.composer.read(cx).value().is_empty() {
            // Handed on rather than let through: past the chat, the
            // workspace takes the action for the palette's.
            let within: Box<dyn Action> = if end {
                Box::new(MoveToEnd)
            } else {
                Box::new(MoveToStart)
            };
            window.dispatch_action(within, cx);
        } else if end {
            self.go_to_end(cx);
        } else {
            self.go_to_start(cx);
        }
    }

    pub(super) fn scroll_to_latest(&self, cx: &mut Context<Self>) {
        self.scroller
            .update(cx, MessageScrollerState::scroll_to_end);
    }
}
