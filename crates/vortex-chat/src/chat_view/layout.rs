//! The chat panel's layout, after the Claude Code VS Code panel: a title
//! bar (in `header`), the transcript timeline, and the composer (in
//! `composer`) or the permission prompt in its place. Over the transcript
//! stays pinned the last message the user sent above its view: the latest
//! once it scrolls away, an earlier one as the user scrolls up past it.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyView, Context, Div, ExternalPaths, Hsla, StyleRefinement, TestSupportExt,
    Window, canvas,
    component::{
        ActiveTheme, Icon,
        input::Search,
        message_scroller::{MessageScroller, MessageScrollerState},
        scroll::Scrollbar,
        v_flex,
    },
    div, px,
};

use super::{
    ChatView, Remedy,
    fit::Fit,
    lookups::{self, Folded},
    pasted::PasteAsText,
    pinned,
    scroll::{GoToEnd, GoToStart, NextMessage, PageDown, PageUp, PreviousMessage},
};
use crate::{
    entry_view::{self, EntryContext, Line},
    failure, spinner,
    transcript::{Entry, EntryId, Status, Tone},
};

impl ChatView {
    /// What the working row says: the turn's verb, or what takes so long.
    pub(super) fn doing(&self) -> spinner::Doing {
        if self.remote_asking() {
            spinner::Doing::Waiting
        } else if self.transcript.compacting() {
            spinner::Doing::Compacting
        } else if let Some(retry) = self.transcript.retrying() {
            spinner::Doing::Retrying(failure::waiting(retry, SystemTime::now()))
        } else if let Some(doing) = spinner::Doing::subagents(self.transcript.subagents().running())
        {
            doing
        } else {
            spinner::Doing::Turn(self.transcript.turns())
        }
    }

    fn render_transcript(&self, cx: &Context<Self>) -> AnyElement {
        if self.transcript.len() == 0 {
            if let Some(card) = self.render_install_card(cx) {
                return card;
            }
            return v_flex()
                .id("chat-empty")
                .test_support()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .text_color(cx.theme().muted_foreground)
                .child(
                    Icon::new(spinner::Brand::of(self.agent_name()).icon())
                        .size_6()
                        .text_color(spinner::accent(cx)),
                )
                .child(format!(
                    "Ask {} about this project.",
                    self.agent_short_name()
                ))
                .children(self.render_agent_picker(cx))
                .into_any_element();
        }
        let view = cx.entity().downgrade();
        let list = MessageScroller::new(
            "chat-transcript",
            self.scroller.clone(),
            move |index, _, cx| {
                view.upgrade().map_or_else(
                    || div().into_any_element(),
                    |entity| entity.read(cx).render_row(index, &view, cx),
                )
            },
        )
        .with_row_style(StyleRefinement::default().pb(px(0.)))
        .with_list_style(StyleRefinement::default().pt(px(pinned::FIRST_ROW_INSET)))
        .size_full()
        .px_4()
        // Its own knows only the rows laid out so far.
        .scrollbar(false);
        let bar = Scrollbar::vertical(&self.scroll.bar).id("chat-scrollbar");
        // The gap is outside the area: the pinned header takes the place of the
        // message's own box at the area's top edge, so a gap inside it would
        // make the hand-over jump by that much.
        v_flex()
            .flex_1()
            .min_h_0()
            .pt(px(pinned::TOP_GAP))
            .child(
                div()
                    .id("chat-transcript-area")
                    .test_support()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.width_watch())
                    .child(list)
                    .child(div().absolute().inset_0().child(bar))
                    .children(self.render_pinned_prompt(cx)),
            )
            .into_any_element()
    }

    /// Remeasures every row when the transcript's width changes, and counts
    /// the change: a message bubble fits its text, whose layout keeps the
    /// width it wrapped at, so after the panel grows back the bubble stayed
    /// narrow until scrolled out of view and back. Its text is rebuilt for
    /// each width, keyed by the count.
    fn width_watch(&self) -> impl IntoElement + use<> {
        let scroller = self.scroller.clone();
        let last = self.transcript_width.clone();
        let geometry = self.geometry.clone();
        let bar = self.scroll.bar.clone();
        canvas(
            move |bounds, _, cx| {
                bar.set_viewport(bounds);
                let (width, changes) = last.get();
                if width == Some(bounds.size.width) {
                    return;
                }
                last.set((
                    Some(bounds.size.width),
                    changes + u32::from(width.is_some()),
                ));
                if width.is_some() {
                    geometry.clear();
                    scroller.update(cx, MessageScrollerState::remeasure);
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// What entry `id` is drawn with.
    fn row_context<'a>(
        &'a self,
        id: EntryId,
        view: &'a gpui_kit::WeakEntity<Self>,
        line: Line,
        cx: &gpui_kit::App,
    ) -> EntryContext<'a> {
        EntryContext {
            id,
            toggled: self.toggled.contains(&id),
            toggled_cards: &self.toggled,
            agents: self.transcript.subagents(),
            view,
            root: &self.cwd,
            width_changes: self.transcript_width.get().1,
            geometry: &self.geometry,
            line,
            columns: Fit::columns(self.text_width(cx), cx),
            found_text: self.found_text(id),
            answer: None,
            agent: crate::agent_title(self.agent_name()),
            remedy: None,
            printed: self.transcript.printed(id),
            on_card: self.transcript.is_on_card(id),
            times: self.transcript.times(id),
            live: self.status() == Status::Running,
        }
    }

    /// Transcript row `index`, or the spinner row after the last entry.
    fn render_row(
        &self,
        index: usize,
        view: &gpui_kit::WeakEntity<Self>,
        cx: &gpui_kit::App,
    ) -> AnyElement {
        let on_timeline = |index: usize| {
            self.transcript
                .entry(index)
                .is_some_and(|(_, entry)| entry_view::on_timeline(entry))
        };
        let running = self.status() == Status::Running;
        let line_above = index > 0 && on_timeline(index - 1);
        let below = index + 1;
        let line_below = on_timeline(below) || (below == self.transcript.len() && running);
        let Some((id, entry)) = self.transcript.entry(index) else {
            if !running {
                return div().into_any_element();
            }
            let context = self.row_context(0, view, Line::new(line_above, false), cx);
            let row = spinner::render(self.spinner.frame, &self.doing(), &context, cx);
            return self.column().child(row).into_any_element();
        };
        let joined = entry_view::on_timeline(entry);
        let line = Line::new(line_above && joined, line_below && joined);
        let mut context = self.row_context(id, view, line, cx);
        let answer = self.written(id, entry);
        context.answer = answer.as_deref();
        let folded = self.folded(index);
        if matches!(folded, Some(Folded::Hidden)) {
            return div().child(self.geometry.row_probe(id)).into_any_element();
        }
        context.remedy = self.remedy_on(id, entry);
        let shut = matches!(folded, Some(Folded::Line { open: false, .. }));
        let line = match folded {
            Some(Folded::Line { said, open }) => {
                Some(lookups::line(said, open, &context, view, cx))
            }
            _ => None,
        };
        let row = (!shut).then(|| self.entry_row(entry, &context, cx));
        self.column()
            .child(self.geometry.row_probe(id))
            .children(line)
            .children(row)
            .into_any_element()
    }
}

impl ChatView {
    fn remedy_on(&self, id: EntryId, entry: &Entry) -> Option<Remedy> {
        let failed = matches!(
            entry,
            Entry::Notice {
                tone: Tone::Failure | Tone::Stopped,
                ..
            }
        );
        let remedy = failed.then(|| self.remedy()).flatten();
        remedy
            .filter(|(failed, _)| *failed == id)
            .map(|(_, remedy)| remedy)
    }

    /// An entry as it is drawn, marked while a search found it.
    fn entry_row(&self, entry: &Entry, context: &EntryContext, cx: &gpui_kit::App) -> AnyElement {
        let row = entry_view::render(entry, context, cx);
        let row = entry_view::stamped(entry, context, row, cx);
        let id = context.id;
        let mark = self.row_mark(id, cx).or_else(|| self.flash(id, cx));
        match mark {
            Some(mark) => marked(id, mark, row, cx),
            None => row,
        }
    }

    /// What holds a row, in the middle of a chat wider than text should run.
    pub(super) fn column(&self) -> gpui_kit::Div {
        div()
            .relative()
            .w_full()
            .mx_auto()
            .when_some(self.widest(), Styled::max_w)
    }
}

/// `row`, marked as a match of the search.
fn marked(id: EntryId, mark: Hsla, row: AnyElement, cx: &gpui_kit::App) -> AnyElement {
    div()
        .id(("found-row", id))
        .test_support()
        .aria_label("Search match")
        .rounded(cx.theme().radius)
        .border_l_2()
        .border_color(mark)
        .bg(mark.opacity(0.4))
        .child(row)
        .into_any_element()
}

impl ChatView {
    fn render_chat(
        &self,
        prompt: Option<AnyView>,
        composer: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Div {
        v_flex()
            .relative()
            .size_full()
            .child(self.fit.probe())
            .child(self.render_header(cx))
            .children(self.render_find(cx))
            .child(self.render_transcript(cx))
            .child(
                // As tall as it needs, but never past the chat: a card that
                // asks gives way first, by scrolling what it asks about.
                v_flex().min_h_0().px_3().pb_3().child(
                    self.column()
                        .flex()
                        .flex_col()
                        .min_h_0()
                        .children(self.render_limit_notices(cx))
                        .children(self.render_steps(cx))
                        .children(self.render_while_running(cx))
                        .children(self.render_unsaved_notice(cx))
                        .child(
                            v_flex()
                                .min_h_0()
                                .gap_2()
                                .children(prompt)
                                .children(composer),
                        ),
                ),
            )
    }
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_scrollbar(window, cx);
        self.fit_placeholder(window, cx);
        let prompt = self.prompt.as_ref().map(|prompt| prompt.view.clone());
        let composer = self
            .prompt
            .as_ref()
            .is_none_or(|prompt| prompt.above_draft)
            .then(|| self.render_composer(window, cx));
        let covered = self.agents.is_some() && !self.agents_beside(cx);
        let (over, under) = if covered {
            (prompt, None)
        } else {
            (None, prompt)
        };
        let chat = Self::under_pages(self.render_chat(under, composer, cx), cx);
        self.with_agents(chat, over, cx)
            .id("chat")
            .test_support()
            .key_context("Chat")
            .on_key_down(cx.listener(Self::on_chat_key))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.page_up(cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.page_down(cx)))
            .on_action(cx.listener(|this, _: &GoToStart, window, cx| {
                this.on_go_to(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoToEnd, window, cx| {
                this.on_go_to(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousMessage, _, cx| this.previous_message(cx)))
            .on_action(cx.listener(|this, _: &NextMessage, _, cx| this.next_message(cx)))
            .on_action(cx.listener(|this, _: &Search, window, cx| this.open_find(window, cx)))
            .on_action(cx.listener(|this, _: &PasteAsText, window, cx| {
                this.paste_as_text(window, cx);
            }))
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.attach_paths(paths.paths().to_vec(), cx);
            }))
            .bg(cx.theme().background)
            .children(self.render_processes(cx))
            .children(self.render_open_paste(cx))
            .children(self.render_picture_viewer(window, cx))
    }
}
