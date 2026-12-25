//! Having a message wait for a usage limit to open, for a user who wants the
//! work to go on with the same account: it stands with the messages waiting
//! for a turn, and is sent when the limit's reset time comes.

use std::time::SystemTime;

use gpui_kit::{
    AnyWindowHandle, App, Context, Window,
    component::{Sizable as _, button::Button},
};
use vortex_agent::Message;

use super::{ChatView, handoff::CARRY_ON};
use crate::{clock, transcript::Status};

impl ChatView {
    /// When the limit in force opens, if the agent said.
    pub(super) fn limit_opens_at(&self) -> Option<SystemTime> {
        self.agent.limit_at(SystemTime::now())?.until
    }

    /// Whether the limit cut a turn off that nothing goes on with yet.
    pub(super) fn is_cut_off(&self) -> bool {
        self.limit.cut && self.waiting().next().is_none()
    }

    /// On the usage limit notice: what is in the box, or a turn the limit
    /// cut off, goes on by itself once the limit opens.
    pub(super) fn wait_offer(&self, now: SystemTime, cx: &Context<Self>) -> Option<Button> {
        let at = clock::reset_label(self.limit_opens_at()?, now);
        let written = !self.box_message(cx).is_empty();
        let label = if written {
            format!("Send at {at}")
        } else if self.is_cut_off() {
            format!("Continue at {at}")
        } else {
            return None;
        };
        Some(
            Button::new("chat-limit-wait")
                .small()
                .label(label)
                .tooltip("Waits here, and goes by itself while Vortex is open")
                .on_click(cx.listener(|this, _, window, cx| {
                    let message = this.box_message(cx);
                    if this.wait_for_limit(message, window, cx) {
                        this.clear_box(window, cx);
                    }
                })),
        )
    }

    /// Has `message`, or with an empty one the turn that was cut off, wait
    /// for the limit to open. `false` when there is nothing to wait with.
    fn wait_for_limit(
        &mut self,
        message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let message = if !message.is_empty() {
            message
        } else if self.is_cut_off() {
            Message::from(CARRY_ON.to_owned())
        } else {
            return false;
        };
        if !self.send_while_running(message, window, cx) {
            return false;
        }
        // What waits goes on with the turn, on this account or another.
        self.limit.cut = false;
        self.limit.window = Some(window.window_handle());
        true
    }

    /// As the notice's button does, for a paired phone.
    ///
    /// # Errors
    /// When nobody knows when the limit opens, or there is nothing to send.
    pub fn remote_wait_for_limit(
        &mut self,
        message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        // It opened while the phone's message was on its way.
        if !self.is_limited() && !message.is_empty() {
            return self.remote_send(message, window, cx).map(|_| ());
        }
        if self.limit_opens_at().is_none() {
            return Err("Vortex does not know when this limit resets.".to_owned());
        }
        if self.wait_for_limit(message, window, cx) {
            Ok(())
        } else {
            Err("There is nothing to send.".to_owned())
        }
    }

    /// Sends what waited for the limit, once none is in force: it opened, or
    /// the chat moved to another account.
    pub(super) fn after_limit(&self, cx: &mut Context<Self>) {
        let waits = self.waiting().next().is_some();
        let Some(window) = self.limit.window.filter(|_| waits) else {
            return;
        };
        if self.is_limited() || self.status() == Status::Running {
            return;
        }
        let chat = cx.entity().downgrade();
        cx.defer(move |cx| send_in(window, &chat, cx));
    }
}

fn send_in(window: AnyWindowHandle, chat: &gpui_kit::WeakEntity<ChatView>, cx: &mut App) {
    let _ = window.update(cx, |_, window, cx| {
        let _ = chat.update(cx, |chat, cx| {
            if !chat.is_limited() && chat.status() != Status::Running {
                chat.send_waiting(false, window, cx);
            }
        });
    });
}
