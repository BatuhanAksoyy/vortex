//! The permission and question cards shown in place of the composer while
//! a request waits for the user.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, EventEmitter, Focusable, Window};
use vortex_agent::SessionCommand;

use super::{ChatView, ShownPrompt};
use crate::{
    permission_prompt::{Answered, PermissionPrompt},
    question_prompt::QuestionPrompt,
};

impl ChatView {
    pub(super) fn answer(
        &mut self,
        answered: &Answered,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(request) = self.transcript.take_permission(&answered.request_id) else {
            return;
        };
        self.send_command(SessionCommand::Permission {
            request_id: request.id,
            decision: answered.decision.clone(),
        });
        self.sync_prompt(window, cx);
        cx.notify();
    }

    /// Shows the oldest unanswered permission request in place of the
    /// composer. Focus follows only if the chat had it: a prompt must never
    /// grab keys typed elsewhere, where a stray `1` would approve a tool call.
    pub(super) fn sync_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pending = self.transcript.pending_permission();
        let shown = self
            .prompt
            .as_ref()
            .map(|prompt| prompt.request_id.as_str());
        if pending.map(|request| request.id.as_str()) == shown {
            return;
        }
        let had_focus = self.chat_focused(window, cx);
        self.prompt = pending.cloned().map(|request| {
            let request_id = request.id.clone();
            if request.questions.is_empty() {
                let agent = self.agent_short_name();
                let prompt =
                    cx.new(|cx| PermissionPrompt::new(request, &self.cwd, agent, window, cx));
                Self::show_prompt(request_id, prompt, window, cx)
            } else {
                let prompt = cx.new(|cx| QuestionPrompt::new(&request, window, cx));
                Self::show_prompt(request_id, prompt, window, cx)
            }
        });
        if had_focus {
            let focus = self.focus_handle(cx);
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn show_prompt<P: Render + Focusable + EventEmitter<Answered>>(
        request_id: String,
        prompt: Entity<P>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ShownPrompt {
        let answered = cx.subscribe_in(&prompt, window, |this, _, answered, window, cx| {
            this.answer(answered, window, cx);
        });
        ShownPrompt {
            request_id,
            focus: prompt.focus_handle(cx),
            view: prompt.into(),
            _answered: answered,
        }
    }

    pub(super) fn chat_focused(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        self.composer.read(cx).focus_handle(cx).is_focused(window)
            || self
                .prompt
                .as_ref()
                .is_some_and(|prompt| prompt.focus.contains_focused(window, cx))
    }
}
