//! The chat panel's layout, after the Claude Code VS Code panel: a title
//! bar (in `header`), the transcript timeline, and the composer (in
//! `composer`) or the permission prompt in its place. Over the transcript
//! stays pinned the last message the user sent above its view: the latest
//! once it scrolls away, an earlier one as the user scrolls up past it.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, ExternalPaths, SharedString, StyleRefinement, TestSupportExt, Window,
    canvas,
    component::{
        ActiveTheme,
        input::Search,
        message_scroller::{MessageScroller, MessageScrollerState},
        tooltip::Tooltip,
        v_flex,
    },
    div, px,
};

use super::ChatView;
use crate::{
    entry_view::{self, EntryContext},
    spinner,
    transcript::{Entry, Status},
};

impl ChatView {
    /// What the working row says: the turn's verb, or what takes so long.
    pub(super) fn doing(&self) -> spinner::Doing {
        if self.transcript.compacting() {
            spinner::Doing::Compacting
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
                .child(div().text_2xl().text_color(spinner::accent(cx)).child("✻"))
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
        .size_full()
        .px_4();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.width_watch())
            .child(list)
            .children(self.render_pinned_prompt(cx))
            .into_any_element()
    }

    /// The last message the user sent above the transcript's view, which
    /// the rows in view answer; a click scrolls back to it. Read each frame,
    /// as scrolling redraws the window anyway.
    fn render_pinned_prompt(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let top = self.scroller.read(cx).logical_scroll_top().item_ix;
        let (row, message) =
            (0..top.min(self.transcript.len())).rev().find_map(|row| {
                match self.transcript.entry(row) {
                    Some((_, Entry::User(message))) => Some((row, message)),
                    _ => None,
                }
            })?;
        let line = message
            .text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())?;
        let theme = cx.theme();
        let scroller = self.scroller.clone();
        let hover = theme.list_hover;
        let pinned = div()
            .id("chat-pinned-prompt")
            .test_support()
            .aria_label(SharedString::from(format!("Your message: {line}")))
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .mx_4()
            .mt_1()
            .px_3()
            .py_1p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .shadow_sm()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .text_sm()
            .truncate()
            .child(line.to_owned())
            .tooltip(|window, cx| Tooltip::new("Scroll to this message").build(window, cx))
            .on_click(move |_, _, cx| {
                scroller.update(cx, |scroller, cx| scroller.scroll_to_item(row, cx));
            });
        Some(pinned.into_any_element())
    }

    /// Remeasures every row when the transcript's width changes, and counts
    /// the change: a message bubble fits its text, whose layout keeps the
    /// width it wrapped at, so after the panel grows back the bubble stayed
    /// narrow until scrolled out of view and back. Its text is rebuilt for
    /// each width, keyed by the count.
    fn width_watch(&self) -> impl IntoElement + use<> {
        let scroller = self.scroller.clone();
        let last = self.transcript_width.clone();
        canvas(
            move |bounds, _, cx| {
                let (width, changes) = last.get();
                if width == Some(bounds.size.width) {
                    return;
                }
                last.set((
                    Some(bounds.size.width),
                    changes + u32::from(width.is_some()),
                ));
                if width.is_some() {
                    scroller.update(cx, MessageScrollerState::remeasure);
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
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
            let context = EntryContext {
                id: 0,
                toggled: false,
                toggled_cards: &self.toggled,
                agents: self.transcript.subagents(),
                view,
                root: &self.cwd,
                width_changes: self.transcript_width.get().1,
                line_above,
                line_below: false,
                found_text: None,
            };
            return spinner::render(self.spinner_frame, &self.doing(), &context, cx);
        };
        let context = EntryContext {
            id,
            toggled: self.toggled.contains(&id),
            toggled_cards: &self.toggled,
            agents: self.transcript.subagents(),
            view,
            root: &self.cwd,
            width_changes: self.transcript_width.get().1,
            line_above: line_above && entry_view::on_timeline(entry),
            line_below: line_below && entry_view::on_timeline(entry),
            found_text: self.found_text(id),
        };
        let row = entry_view::render(entry, &context, cx);
        let Some(mark) = self.row_mark(id, cx) else {
            return row;
        };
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
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bottom = match &self.prompt {
            Some(prompt) => prompt.view.clone().into_any_element(),
            None => self.render_composer(window, cx),
        };
        v_flex()
            .id("chat")
            .test_support()
            .on_key_down(cx.listener(Self::on_chat_key))
            .on_action(cx.listener(|this, _: &Search, window, cx| this.open_find(window, cx)))
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.attach_paths(paths.paths().to_vec(), cx);
            }))
            .relative()
            .size_full()
            .bg(cx.theme().background)
            .child(self.render_header(cx))
            .children(self.render_look_bar(cx))
            .children(self.render_find(cx))
            .child(self.render_transcript(cx))
            .child(
                div()
                    .px_3()
                    .pb_3()
                    .children(self.render_limit_notice(cx))
                    .children(self.render_while_running(cx))
                    .child(bottom),
            )
            .children(self.render_agents(cx))
            .children(self.render_processes(cx))
            .children(self.render_picture_viewer(window, cx))
    }
}
