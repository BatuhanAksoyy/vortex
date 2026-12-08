//! A message sent while the agent works waits over the composer and starts
//! the next turn once this one ends, as Codex does. Until then it can be
//! steered into the running turn, which the agent takes at its next step,
//! or handed to a subagent that works in the background while the turn
//! goes on.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
};
use vortex_agent::{Message, SessionCommand};

use super::ChatView;
use crate::transcript::Status;

/// The messages waiting for the running turn to end, oldest first.
#[derive(Default)]
pub(super) struct Busy {
    waiting: Vec<Message>,
}

impl ChatView {
    /// Has `message` wait for the running turn to end. `false` while it is
    /// not taken yet.
    pub(super) fn send_while_running(
        &mut self,
        message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_send_in_mode(window, cx) {
            return false;
        }
        self.busy.waiting.push(message);
        cx.notify();
        true
    }

    /// The messages waiting for the running turn to end, oldest first.
    #[must_use]
    pub fn waiting(&self) -> &[Message] {
        &self.busy.waiting
    }

    /// Sends the waiting message at `index` into the running turn now, or
    /// with `background` has the agent hand it to a subagent there.
    pub fn steer(
        &mut self,
        index: usize,
        background: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index >= self.busy.waiting.len() || self.status() != Status::Running {
            return;
        }
        let Some(commands) = self.ensure_session(window, cx) else {
            return;
        };
        let shown = self.busy.waiting[index].clone();
        let mut sent = shown.clone();
        if background {
            sent.text = self.backend.aside(&shown.text);
        }
        if commands.try_send(SessionCommand::Steer(sent)).is_err() {
            return;
        }
        self.busy.waiting.remove(index);
        let change = self.transcript.push_user(shown);
        self.apply_change(change, cx);
        if background {
            let notice = "↳ Handed to a subagent in the background".to_owned();
            let change = self.transcript.push_notice(notice);
            self.apply_change(change, cx);
        }
        cx.notify();
    }

    /// Takes the waiting message at `index` back into the box.
    fn withdraw(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.busy.waiting.len() {
            return;
        }
        let message = self.busy.waiting.remove(index);
        self.put_back(vec![message], window, cx);
    }

    /// Once the turn has ended, the first waiting message starts the next,
    /// and the rest wait for that one. If the agent exited, or the next
    /// turn cannot start, they go back into the box.
    pub(super) fn send_waiting(
        &mut self,
        exited: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut waiting = std::mem::take(&mut self.busy.waiting);
        if waiting.is_empty() {
            return;
        }
        let first = waiting.remove(0);
        if !exited && self.submit(first.clone(), window, cx) {
            // Taken by `submit` too should the next turn already run.
            self.busy.waiting.extend(waiting);
            return;
        }
        waiting.insert(0, first);
        waiting.append(&mut self.busy.waiting);
        self.put_back(waiting, window, cx);
    }

    /// Puts `messages` into the box after what it holds, to send again.
    fn put_back(&mut self, messages: Vec<Message>, window: &mut Window, cx: &mut Context<Self>) {
        let (mut text, _) = self.composer_text(cx);
        for message in messages {
            if !text.trim().is_empty() && !message.text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(&message.text);
            self.restore_attachments(message, cx);
        }
        self.show_in_composer(&text, window, cx);
        cx.notify();
    }

    /// The waiting messages, each with its ways to go now.
    pub(super) fn render_while_running(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if self.busy.waiting.is_empty() {
            return None;
        }
        let rows = (self.busy.waiting.iter().enumerate())
            .map(|(index, message)| Self::render_waiting(index, message, cx));
        Some(
            v_flex()
                .id("waiting-messages")
                .test_support()
                .mb_2()
                .gap_1()
                .children(rows)
                .into_any_element(),
        )
    }

    fn render_waiting(index: usize, message: &Message, cx: &Context<Self>) -> AnyElement {
        let id = |name: &str| SharedString::from(format!("waiting-{name}-{index}"));
        let steer = Button::new(id("steer"))
            .small()
            .outline()
            .label("Steer")
            .tooltip("Send now: the agent takes it at its next step")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.steer(index, false, window, cx);
            }));
        let background = Button::new(id("background"))
            .small()
            .ghost()
            .label("Run in background")
            .tooltip("The agent hands it to a subagent and carries on")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.steer(index, true, window, cx);
            }));
        let withdraw = Button::new(id("withdraw"))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Take back to edit")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.withdraw(index, window, cx);
            }));
        let attached = message.files.len() + message.pictures.len();
        let text = match (message.text.lines().next(), attached) {
            (Some(line), _) => line.to_owned(),
            (None, n) => format!("{n} attached"),
        };
        h_flex()
            .id(id("row"))
            .test_support()
            .px_2()
            .py_1()
            .gap_1()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(SharedString::from(text)),
            )
            .child(steer)
            .child(background)
            .child(withdraw)
            .into_any_element()
    }
}
