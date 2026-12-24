//! The transcript's scrollbar, which stands for the whole conversation
//! though only the rows near the view were ever laid out.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    Bounds, ListOffset, Pixels, Point, Size, component::scroll::ScrollbarHandle, point, px, size,
};

/// The transcript as its scrollbar sees it. A row not laid out yet counts
/// for as much as the others do on average.
#[derive(Clone, Default)]
pub(in crate::chat_view) struct TranscriptBar(pub(super) Rc<RefCell<Bar>>);

#[derive(Default)]
pub(super) struct Bar {
    pub(super) viewport: Bounds<Pixels>,
    pub(super) heights: Vec<Pixels>,
    /// How far the view's top is from the transcript's.
    pub(super) offset: Pixels,
    /// Where the scrollbar was dragged to, until the list follows.
    pub(super) asked: Option<Pixels>,
    /// While dragged the heights stay as they were, or the thumb would slip
    /// from under the pointer as rows are laid out.
    pub(super) dragged: bool,
}

impl Bar {
    fn total(&self) -> Pixels {
        self.heights.iter().copied().sum()
    }

    pub(super) fn last_offset(&self) -> Pixels {
        (self.total() - self.viewport.size.height).max(px(0.))
    }

    /// What the view's top shows at the end of the conversation, with
    /// `inset` above its first row.
    fn top_at_end(&self, inset: Pixels) -> ListOffset {
        let above = self.total() + inset - self.viewport.size.height;
        if above <= inset {
            return ListOffset {
                item_ix: 0,
                offset_in_item: above.max(px(0.)),
            };
        }
        self.row_at(above - inset)
    }

    /// The row at `offset`, and how far into it that is.
    pub(super) fn row_at(&self, offset: Pixels) -> ListOffset {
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
    pub(in crate::chat_view) fn top_at_end(&self, inset: Pixels) -> ListOffset {
        self.0.borrow().top_at_end(inset)
    }

    pub(in crate::chat_view) fn set_viewport(&self, viewport: Bounds<Pixels>) {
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

#[cfg(test)]
mod tests {
    use super::{Bar, Bounds, point, px, size};

    #[test]
    fn at_the_end_a_short_conversation_is_in_view_from_its_start() {
        let bar = |heights: &[f32]| Bar {
            viewport: Bounds::new(point(px(0.), px(0.)), size(px(300.), px(100.))),
            heights: heights.iter().map(|height| px(*height)).collect(),
            ..Bar::default()
        };
        let top = |heights: &[f32]| {
            let top = bar(heights).top_at_end(px(8.));
            (top.item_ix, top.offset_in_item)
        };
        assert_eq!(top(&[40., 20.]), (0, px(0.)));
        // The space above the first row counts as part of it.
        assert_eq!(top(&[40., 56.]), (0, px(4.)));
        assert_eq!(top(&[40., 30., 90.]), (1, px(20.)));
    }
}
