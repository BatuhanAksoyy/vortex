//! The user's last message above the transcript's view, pinned over it. It
//! hands over to the message's own box as that box scrolls into view, and
//! the one before it slides in under it the same way, so the header and the
//! message never show twice nor jump. That needs where rows sit, which the
//! list keeps to itself, so each row reports its size as it is painted.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, Context, Pixels, SharedString, TestSupportExt, canvas,
    component::{ActiveTheme, tooltip::Tooltip},
    div, px,
};

use super::ChatView;
use crate::{
    entry_view, spinner,
    transcript::{Entry, EntryId, Transcript},
};

/// The space the list leaves above its first row, which a row's scroll
/// offset counts but the row's own size does not.
pub(super) const FIRST_ROW_INSET: f32 = 8.;
/// The space between the title bar and the transcript, so the pinned
/// header does not sit against the bar.
pub(super) const TOP_GAP: f32 = 8.;
/// What the header is taken to measure until it has been painted once.
const HEADER_GUESS: f32 = 34.;

#[derive(Clone, Copy)]
struct Row {
    top: Pixels,
    height: Pixels,
    /// How far a user message's box sits below its row's top: the sent
    /// time goes above it.
    box_offset: Pixels,
}

#[derive(Default)]
struct Inner {
    rows: HashMap<EntryId, Row>,
    header: Option<Pixels>,
}

/// Where the rows last painted sat. Row sizes do not depend on the scroll
/// position, so they give the same answer on the frame that scrolls.
#[derive(Clone, Default)]
pub struct RowGeometry(Rc<RefCell<Inner>>);

impl RowGeometry {
    /// Forgets every row, as the rows' sizes changed or are not the same.
    pub fn clear(&self) {
        self.0.borrow_mut().rows.clear();
    }

    fn measure_row(&self, id: EntryId, bounds: Bounds<Pixels>) {
        let mut inner = self.0.borrow_mut();
        let box_offset = inner.rows.get(&id).map_or(px(0.), |row| row.box_offset);
        let (top, height) = (bounds.origin.y, bounds.size.height);
        inner.rows.insert(
            id,
            Row {
                top,
                height,
                box_offset,
            },
        );
    }

    /// Called after the row's own, which comes first in the same frame.
    fn measure_box(&self, id: EntryId, bounds: Bounds<Pixels>) {
        if let Some(row) = self.0.borrow_mut().rows.get_mut(&id) {
            row.box_offset = bounds.origin.y - row.top;
        }
    }

    fn height(&self, id: EntryId) -> Option<Pixels> {
        self.0.borrow().rows.get(&id).map(|row| row.height)
    }

    fn box_offset(&self, id: EntryId) -> Pixels {
        self.0
            .borrow()
            .rows
            .get(&id)
            .map_or(px(0.), |row| row.box_offset)
    }

    fn header_height(&self) -> Pixels {
        self.0.borrow().header.unwrap_or(px(HEADER_GUESS))
    }

    fn set_header_height(&self, height: Pixels) {
        self.0.borrow_mut().header = Some(height);
    }

    /// Reports the size of the row it is the first child of.
    pub fn row_probe(&self, id: EntryId) -> impl IntoElement + use<> {
        let geometry = self.clone();
        probe(move |bounds| geometry.measure_row(id, bounds))
    }

    /// Reports where a message's box sits in its row.
    pub fn box_probe(&self, id: EntryId) -> impl IntoElement + use<> {
        let geometry = self.clone();
        probe(move |bounds| geometry.measure_box(id, bounds))
    }
}

fn probe(measure: impl Fn(Bounds<Pixels>) + 'static) -> impl IntoElement {
    canvas(move |bounds, _, _| measure(bounds), |_, (), _, _| {})
        .absolute()
        .size_full()
}

/// The message to pin and how far its header sits from the transcript's top
/// edge, which is zero until the next message pushes it up.
struct Placement {
    row: usize,
    offset: Pixels,
}

impl ChatView {
    /// The last message the user sent above the transcript's view, which
    /// the rows in view answer; a click scrolls back to it. Read each frame,
    /// as scrolling redraws the window anyway.
    pub(super) fn render_pinned_prompt(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let Placement { row, offset } = self.pinned_placement(cx)?;
        let Some((_, Entry::User(message))) = self.transcript.entry(row) else {
            return None;
        };
        let line = message
            .text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())?;
        let theme = cx.theme();
        let accent = spinner::accent(cx);
        let scroller = self.scroller.clone();
        let geometry = self.geometry.clone();
        let measure = probe(move |bounds| geometry.set_header_height(bounds.size.height));
        // The box is tinted, so what scrolls under the header needs an opaque
        // layer below it to be hidden.
        let pinned = div()
            .id("chat-pinned-prompt")
            .test_support()
            .aria_label(SharedString::from(format!("Your message: {line}")))
            .absolute()
            .top(offset)
            .left_0()
            .right_0()
            .mx_4()
            .rounded(theme.radius * 1.5)
            .bg(theme.background)
            .cursor_pointer()
            .group("chat-pinned-prompt")
            .child(measure)
            .child(
                entry_view::user_box(cx)
                    .group_hover("chat-pinned-prompt", move |style| {
                        style.border_color(accent.opacity(0.6))
                    })
                    .truncate()
                    .child(line.to_owned()),
            )
            .tooltip(|window, cx| Tooltip::new("Scroll to this message").build(window, cx))
            .on_click(move |_, _, cx| {
                scroller.update(cx, |scroller, cx| scroller.scroll_to_item(row, cx));
            });
        Some(pinned.into_any_element())
    }

    fn pinned_placement(&self, cx: &Context<Self>) -> Option<Placement> {
        let list = self.scroller.read(cx).logical_scroll_top();
        let top = list.item_ix;
        let inset = if top == 0 {
            px(FIRST_ROW_INSET)
        } else {
            px(0.)
        };
        let scrolled = list.offset_in_item - inset;
        let row = pinned_row(&self.transcript, &self.geometry, top, scrolled)?;
        let offset = push(&self.transcript, &self.geometry, row, top, scrolled);
        let height = self.geometry.header_height();
        (offset > -height).then_some(Placement { row, offset })
    }
}

fn user_row(transcript: &Transcript, row: usize) -> bool {
    matches!(transcript.entry(row), Some((_, Entry::User(_))))
}

/// The latest message whose box has scrolled off the top: those above the
/// first row in view, and that row too once its box does not show.
fn pinned_row(
    transcript: &Transcript,
    geometry: &RowGeometry,
    top: usize,
    scrolled: Pixels,
) -> Option<usize> {
    let top_box_gone = transcript.entry(top).is_some_and(|(id, entry)| {
        matches!(entry, Entry::User(_)) && scrolled > geometry.box_offset(id)
    });
    let above = if top_box_gone { top + 1 } else { top };
    (0..above.min(transcript.len()))
        .rev()
        .find(|row| user_row(transcript, *row))
}

/// How far the next message's row pushes the pinned header up: its top edge
/// is where the header's bottom stops, so the header ends where the row
/// starts. Zero when that row is far off or its place is not known.
fn push(
    transcript: &Transcript,
    geometry: &RowGeometry,
    pinned: usize,
    top: usize,
    scrolled: Pixels,
) -> Pixels {
    let Some(next) = (pinned + 1..transcript.len()).find(|row| user_row(transcript, *row)) else {
        return px(0.);
    };
    let header = geometry.header_height();
    let mut edge = -scrolled;
    for row in top..next {
        if edge >= header {
            return px(0.);
        }
        let Some(height) = transcript
            .entry(row)
            .and_then(|(id, _)| geometry.height(id))
        else {
            return px(0.);
        };
        edge += height;
    }
    (edge - header).min(px(0.))
}
