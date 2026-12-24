//! How the conversation is laid out to read: lines kept at a length that is
//! easy to follow, and what the agent only looked up folded into one line.

use std::{collections::HashSet, ops::Range};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Pixels, Rems, SharedString, TestSupportExt, WeakEntity,
    component::{ActiveTheme as _, Icon, h_flex, message_scroller::MessageScrollerState},
    rems,
};

use super::ChatView;
use crate::{
    entry_view::{self, EntryContext, links::Answers},
    scale::ScaledIcon as _,
    tool_format::Lookup,
    transcript::{Entry, EntryId},
};

/// The widest text runs unless told otherwise: about a hundred characters.
const TEXT_WIDTH: Rems = rems(52.);
/// Fewer lookups than this in a row stay rows of their own.
const FEWEST: usize = 3;

/// How the conversation is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// Text runs across the whole chat, however wide it is.
    pub full_width: bool,
    /// Lookups that follow each other show as one line.
    pub group_lookups: bool,
}

impl Default for Reading {
    fn default() -> Self {
        Self {
            full_width: false,
            group_lookups: true,
        }
    }
}

/// How the conversation is laid out now.
#[derive(Default)]
pub(super) struct Reader {
    look: Reading,
    /// What the agent wrote, as it is shown.
    pub(super) answers: Answers,
    /// The first of each run of lookups the user opened.
    open: HashSet<EntryId>,
}

/// What the row of an entry shows of the lookups it stands among.
pub(super) enum Folded {
    /// The line that stands for the others, over this one's own row while
    /// they are `open`.
    Line { said: String, open: bool },
    /// Nothing: the line above stands for it.
    Hidden,
}

impl ChatView {
    pub fn set_reading(&mut self, reading: Reading, cx: &mut Context<Self>) {
        if self.reader.look != reading {
            self.reader.look = reading;
            self.remeasure_rows(cx);
        }
    }

    /// Lays every row out again, as what they show changed.
    pub(super) fn remeasure_rows(&mut self, cx: &mut Context<Self>) {
        self.scroller.update(cx, MessageScrollerState::remeasure);
        cx.notify();
    }

    /// The widest a row's content is, if it is limited.
    pub(super) fn widest(&self) -> Option<Rems> {
        (!self.reader.look.full_width).then_some(TEXT_WIDTH)
    }

    /// How wide the conversation's rows are.
    pub(super) fn text_width(&self, cx: &App) -> Pixels {
        let whole = self.fit.size().width;
        self.widest().map_or(whole, |widest| {
            whole.min(widest.to_pixels(cx.theme().font_size))
        })
    }

    /// The lookups row `index` is among, once there are enough of them.
    pub(super) fn lookup_run(&self, index: usize) -> Option<Range<usize>> {
        let looked_up = |row: usize| self.lookup(row).is_some();
        // A search goes to matches in any of them.
        if !self.reader.look.group_lookups || self.find.is_some() || !looked_up(index) {
            return None;
        }
        let start = (0..index)
            .rev()
            .take_while(|row| looked_up(*row))
            .last()
            .unwrap_or(index);
        let end = (index + 1..self.transcript.len())
            .take_while(|row| looked_up(*row))
            .last()
            .unwrap_or(index);
        (end + 1 - start >= FEWEST).then_some(start..end + 1)
    }

    /// What row `row` looked up, when it is done and nothing it found is to
    /// be seen: not an error, nor a picture.
    fn lookup(&self, row: usize) -> Option<Lookup> {
        let (_, Entry::Tool { call, result }) = self.transcript.entry(row)? else {
            return None;
        };
        let result = result.as_ref()?;
        if result.is_error || !result.pictures.is_empty() {
            return None;
        }
        Lookup::of(&call.name)
    }

    pub(super) fn folded(&self, index: usize) -> Option<Folded> {
        let rows = self.lookup_run(index)?;
        let (first, _) = self.transcript.entry(rows.start)?;
        let open = self.reader.open.contains(&first);
        if index > rows.start {
            return (!open).then_some(Folded::Hidden);
        }
        let all: Vec<Lookup> = rows.filter_map(|row| self.lookup(row)).collect();
        Some(Folded::Line {
            said: Lookup::said(&all),
            open,
        })
    }

    pub(super) fn toggle_lookups(&mut self, first: EntryId, cx: &mut Context<Self>) {
        if !self.reader.open.remove(&first) {
            self.reader.open.insert(first);
        }
        self.remeasure_rows(cx);
    }
}

/// The line that stands for a run of lookups; a click opens or folds them.
pub(super) fn line(
    said: String,
    open: bool,
    context: &EntryContext,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> AnyElement {
    let (view, first) = (view.clone(), context.id);
    let chevron = if open {
        gpui_kit::assets::IconName::ChevronDown
    } else {
        gpui_kit::assets::IconName::ChevronRight
    };
    let theme = cx.theme();
    entry_view::timeline_row(theme.success, context, cx)
        .child(
            h_flex()
                .id(("lookups", first))
                .test_support()
                .aria_label(SharedString::from(said.clone()))
                .gap_1()
                .text_color(theme.muted_foreground)
                .cursor_pointer()
                .child(said)
                .child(Icon::new(chevron).in_row())
                .on_click(move |_, _, cx| {
                    let _ = view.update(cx, |view, cx| view.toggle_lookups(first, cx));
                }),
        )
        .into_any_element()
}
