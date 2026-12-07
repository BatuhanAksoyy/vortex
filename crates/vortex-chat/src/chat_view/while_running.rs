//! A message sent while the agent works: queued for the agent's next step,
//! sent once the turn is stopped, or handed to a subagent in the background
//! while the turn goes on. The settings say which, or the chat asks each
//! time with a strip over the composer, where Enter takes the setting's
//! choice and Escape closes it.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div,
};
use vortex_agent::{Message, SessionCommand};

use super::ChatView;
use crate::transcript::Status;

/// What a message sent while the agent works does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WhileRunning {
    /// The agent takes it at its next step and carries on.
    #[default]
    Queue,
    /// The turn stops, and the message starts the next.
    Interrupt,
    /// The agent hands it to a subagent in the background and carries on.
    Subagent,
}

impl WhileRunning {
    const ALL: [Self; 3] = [Self::Queue, Self::Interrupt, Self::Subagent];

    fn label(self) -> &'static str {
        match self {
            Self::Queue => "Queue",
            Self::Interrupt => "Stop and send",
            Self::Subagent => "Background subagent",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Queue => "while-running-queue",
            Self::Interrupt => "while-running-interrupt",
            Self::Subagent => "while-running-subagent",
        }
    }
}

pub(super) struct Busy {
    send: WhileRunning,
    ask: bool,
    /// Whether the strip asking about the box's message shows.
    asking: bool,
    /// Sent once the stopped turn has ended.
    after_stop: Option<Message>,
}

impl Default for Busy {
    fn default() -> Self {
        Self {
            send: WhileRunning::Queue,
            ask: true,
            asking: false,
            after_stop: None,
        }
    }
}

impl ChatView {
    /// What a message sent while the agent works does, and whether the
    /// chat asks each time.
    pub fn set_while_running(&mut self, send: WhileRunning, ask: bool, cx: &mut Context<Self>) {
        self.busy.send = send;
        self.busy.ask = ask;
        cx.notify();
    }

    /// Sends `message` while a turn runs: as `how` says, else as the
    /// settings say, or asks first. `false` while it is not sent yet.
    pub(super) fn send_while_running(
        &mut self,
        message: Message,
        how: Option<WhileRunning>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_send_in_mode(window, cx) {
            return false;
        }
        let how = match how {
            Some(how) => how,
            // A second Enter takes the strip's first choice.
            None if self.busy.ask && !self.busy.asking => {
                self.busy.asking = true;
                cx.notify();
                return false;
            }
            None => self.busy.send,
        };
        self.busy.asking = false;
        match how {
            WhileRunning::Queue => self.queue(message.clone(), message, window, cx),
            WhileRunning::Subagent => {
                let mut sent = message.clone();
                sent.text = self.backend.aside(&message.text);
                if !self.queue(message, sent, window, cx) {
                    return false;
                }
                let notice = "↳ Handed to a subagent in the background".to_owned();
                let change = self.transcript.push_notice(notice);
                self.apply_change(change, cx);
                true
            }
            WhileRunning::Interrupt => {
                self.busy.after_stop = Some(message);
                self.interrupt(window, cx);
                true
            }
        }
    }

    /// Shows `shown` in the transcript and has the agent take `sent` at
    /// its next step.
    fn queue(
        &mut self,
        shown: Message,
        sent: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(commands) = self.ensure_session(window, cx) else {
            return false;
        };
        if commands.try_send(SessionCommand::Send(sent)).is_err() {
            return false;
        }
        let change = self.transcript.push_user(shown);
        self.apply_change(change, cx);
        true
    }

    /// Sends the box's message as `how` says, from the strip.
    fn send_box_while_running(
        &mut self,
        how: WhileRunning,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = self.box_message(cx);
        if message.is_empty() || self.status() != Status::Running {
            self.busy.asking = false;
            cx.notify();
            return;
        }
        if self.send_while_running(message, Some(how), window, cx) {
            self.clear_box(window, cx);
        }
    }

    /// Escape on the strip closes it, keeping the message in the box.
    pub(super) fn close_while_running(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.busy.asking {
            return false;
        }
        self.busy.asking = false;
        cx.notify();
        true
    }

    /// Sends the message the stopped turn waited for once it has ended;
    /// if the agent exited instead, puts it back in the box.
    pub(super) fn send_after_stop(
        &mut self,
        exited: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy.asking = false;
        let Some(message) = self.busy.after_stop.take() else {
            return;
        };
        if !exited && self.submit(message.clone(), window, cx) {
            return;
        }
        self.show_in_composer(&message.text, window, cx);
        self.restore_attachments(message, cx);
    }

    /// The strip asking what to do with the box's message.
    pub(super) fn render_while_running(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.busy.asking || self.status() != Status::Running {
            return None;
        }
        let first = self.busy.send;
        let rest = WhileRunning::ALL.into_iter().filter(|how| *how != first);
        let buttons = std::iter::once(first).chain(rest).map(|how| {
            let button = Button::new(how.id()).small().label(how.label());
            let button = if how == first {
                button.primary().tooltip("Enter")
            } else {
                button.ghost()
            };
            button.on_click(cx.listener(move |this, _, window, cx| {
                this.send_box_while_running(how, window, cx);
            }))
        });
        let close = Button::new("while-running-close")
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Escape")
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_while_running(cx);
            }));
        let question = format!(
            "{} is working. Send this message as:",
            self.agent_short_name()
        );
        Some(
            h_flex()
                .id("while-running")
                .test_support()
                .mb_2()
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
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(SharedString::from(question)),
                )
                .children(buttons)
                .child(close)
                .into_any_element(),
        )
    }
}
