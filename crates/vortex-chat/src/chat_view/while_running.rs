//! A message sent while the agent works, or told to wait for a usage limit,
//! waits over the composer. The first starts
//! the next turn once this one ends, as Codex does. Until then it can be
//! steered into the running turn, which the agent takes at its next step,
//! or handed to a subagent that works in the background while the turn
//! goes on.

mod order;

use std::{collections::VecDeque, time::SystemTime};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Icon, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
};
use vortex_agent::{Message, SessionCommand, Steering};

use super::{ChatView, remote_controls::RemoteChoice};
use crate::{
    clock,
    scale::{ScaledButton as _, ScaledText as _},
    transcript::Status,
};

/// The messages waiting for the running turn to end, oldest first.
#[derive(Default)]
pub(super) struct Busy {
    waiting: VecDeque<Waiting>,
    next_id: u64,
    /// Where the message taken back into the box last stood.
    edited_at: Option<usize>,
}

struct Waiting {
    id: u64,
    message: Message,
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
        let id = self.busy.next_id;
        self.busy.next_id += 1;
        self.busy.add(Waiting { id, message });
        cx.notify();
        true
    }

    /// The messages waiting for the running turn to end, oldest first.
    pub fn waiting(&self) -> impl Iterator<Item = &Message> {
        self.busy.waiting.iter().map(|item| &item.message)
    }

    /// Sends the waiting message identified by `id` into the running turn now, or
    /// with `background` has the agent hand it to a subagent there.
    pub fn steer(
        &mut self,
        id: u64,
        background: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.status() != Status::Running {
            return;
        }
        let Some(index) = self.busy.waiting.iter().position(|item| item.id == id) else {
            return;
        };
        let Some(commands) = self.ensure_session(window, cx) else {
            return;
        };
        let shown = self.busy.waiting[index].message.clone();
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
        self.scroll_to_latest(cx);
        if background {
            let notice = "↳ Handed to a subagent in the background".to_owned();
            let change = self.transcript.push_notice(notice);
            self.apply_change(change, cx);
        }
        cx.notify();
    }

    /// Takes the waiting message identified by `id` back into the box.
    fn withdraw(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.busy.waiting.iter().position(|item| item.id == id) else {
            return;
        };
        if let Some(waiting) = self.busy.take_to_edit(index) {
            self.put_back([waiting.message], window, cx);
        }
    }

    /// The waiting messages as a phone shows them, the next one first.
    pub(super) fn remote_waiting(&self) -> Vec<RemoteChoice> {
        let waiting = self.busy.waiting.iter();
        waiting
            .map(|item| RemoteChoice {
                id: item.id.to_string(),
                name: preview(&item.message),
                description: self.waits_until().unwrap_or_default(),
            })
            .collect()
    }

    /// When the waiting messages go, while a usage limit holds them.
    fn waits_until(&self) -> Option<String> {
        let at = self.limit_opens_at()?;
        let at = clock::reset_label(at, SystemTime::now());
        Some(format!("Sends at {at}"))
    }

    /// Drops the waiting message `id`, as asked on the phone.
    pub fn remote_unqueue(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let waiting = &mut self.busy.waiting;
        let Some(index) = waiting.iter().position(|item| item.id.to_string() == id) else {
            return Err("That message has already been sent.".to_owned());
        };
        waiting.remove(index);
        cx.notify();
        Ok(())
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
        let Some(first) = waiting.pop_front() else {
            return;
        };
        if !exited && self.submit(first.message.clone(), window, cx) {
            self.busy.first_went();
            // Taken by `submit` too should the next turn already run.
            self.busy.waiting.extend(waiting);
            return;
        }
        waiting.push_front(first);
        waiting.append(&mut self.busy.waiting);
        self.put_back(waiting.into_iter().map(|item| item.message), window, cx);
    }

    /// Drops the waiting messages, which were kept elsewhere.
    pub(super) fn forget_waiting(&mut self) {
        self.busy.waiting.clear();
    }

    /// Puts every waiting message back into the box.
    pub(super) fn take_back_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = std::mem::take(&mut self.busy.waiting);
        if !waiting.is_empty() {
            self.put_back(waiting.into_iter().map(|item| item.message), window, cx);
        }
    }

    /// Puts `messages` into the box after what it holds, to send again.
    fn put_back(
        &mut self,
        messages: impl IntoIterator<Item = Message>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        let rows = (self.busy.waiting.iter())
            .map(|waiting| self.render_waiting(waiting.id, &waiting.message, cx));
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

    /// `row` with the ways its message may go into the running turn.
    fn with_steering<Row: ParentElement>(&self, row: Row, index: u64, cx: &Context<Self>) -> Row {
        let compact = self.fit.is_compact();
        let id = |name: &str| SharedString::from(format!("waiting-{name}-{index}"));
        let steer = Button::new(id("steer"))
            .outline()
            .control_fitted(
                Icon::new(gpui_kit::assets::IconName::ArrowRight),
                "Steer",
                compact,
            )
            .flex_none()
            .tooltip("Send now: the agent takes it at its next step")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.steer(index, false, window, cx);
            }));
        let background = Button::new(id("background"))
            .ghost()
            .control_fitted(
                Icon::new(gpui_kit::assets::IconName::Bot),
                "Run in background",
                compact,
            )
            .flex_none()
            .tooltip("The agent hands it to a subagent and carries on")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.steer(index, true, window, cx);
            }));
        row.child(steer).child(background)
    }

    fn render_waiting(&self, index: u64, message: &Message, cx: &Context<Self>) -> AnyElement {
        let steers =
            self.status() == Status::Running && self.backend.features().steering == Steering::Taken;
        let id = |name: &str| SharedString::from(format!("waiting-{name}-{index}"));
        let withdraw = Button::new(id("withdraw"))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .flex_none()
            .accessibility_label("Take back to edit")
            .tooltip("Take back to edit")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.withdraw(index, window, cx);
            }));
        let words = preview(message);
        let row = h_flex()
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
                    .id(id("words"))
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(SharedString::from(words.clone()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.withdraw(index, window, cx);
                    })),
            )
            .when(steers, |row| self.with_steering(row, index, cx))
            .children(self.waits_until().map(|text| {
                div()
                    .id(id("until"))
                    .test_support()
                    .aria_label(SharedString::from(text.clone()))
                    .flex_none()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(text)
            }))
            .child(withdraw);
        self.in_order(row, index, &words, cx)
    }
}

fn preview(message: &Message) -> String {
    message.text.lines().next().map_or_else(
        || format!("{} attached", message.files.len() + message.pictures.len()),
        str::to_owned,
    )
}
