//! The permission and question cards shown while a request waits for the
//! user: in place of an empty composer, or above one that holds a draft.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, EventEmitter, Focusable, Window};
use vortex_agent::{Decision, SessionCommand};

use super::{ChatView, ShownPrompt};
use crate::{
    permission_prompt::{Asker, CardEvent, PermissionPrompt},
    question_prompt::QuestionPrompt,
};

impl ChatView {
    pub(super) fn answer(
        &mut self,
        request_id: &str,
        decision: Decision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(request) = self.transcript.take_permission(request_id) else {
            return;
        };
        self.send_command(SessionCommand::Permission {
            request_id: request.id,
            decision,
        });
        self.sync_prompt(window, cx);
        cx.notify();
    }

    /// Takes words typed at a card as a message: its box opens below the
    /// card, as it does for a draft, and the keyboard goes on there.
    fn write_from_card(&mut self, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(prompt) = &mut self.prompt {
            prompt.above_draft = true;
        }
        let text = format!("{}{typed}", self.composer.read(cx).value());
        self.show_in_composer(&text, window, cx);
        window.focus(&self.composer.read(cx).focus_handle(cx), cx);
        cx.notify();
    }

    /// Shows the oldest unanswered permission request. Focus follows only
    /// from an earlier prompt or an empty composer: a prompt must never grab
    /// keys typed elsewhere, where a stray `1` would approve a tool call.
    /// A draft counts as elsewhere, so its composer stays, with the keyboard.
    pub(super) fn sync_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pending = self.transcript.pending_permission();
        let shown = self
            .prompt
            .as_ref()
            .map(|prompt| prompt.request_id.as_str());
        if pending.map(|request| request.id.as_str()) == shown {
            return;
        }
        // The card asks about what the agent just did, which a user who has
        // scrolled up would answer unseen.
        if pending.is_some_and(|request| request.subagent.is_none()) {
            self.scroll_to_latest(cx);
        }
        let has_draft = !self.composer.read(cx).value().is_empty();
        let answering = self.prompt_focused(window, cx);
        let in_composer = self.composer.read(cx).focus_handle(cx).is_focused(window);
        self.prompt = pending.cloned().map(|request| {
            let request_id = request.id.clone();
            if request.questions.is_empty() {
                let asker = Asker {
                    root: &self.cwd,
                    agent: self.agent_short_name(),
                    chat: cx.weak_entity(),
                };
                let prompt = cx.new(|cx| PermissionPrompt::new(request, asker, window, cx));
                Self::show_prompt(request_id, prompt, has_draft, window, cx)
            } else {
                let prompt = cx.new(|cx| QuestionPrompt::new(&request, window, cx));
                Self::show_prompt(request_id, prompt, has_draft, window, cx)
            }
        });
        if answering || (in_composer && !has_draft) {
            let focus = match &self.prompt {
                Some(prompt) => prompt.focus.clone(),
                None => self.composer.read(cx).focus_handle(cx),
            };
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn show_prompt<P: Render + Focusable + EventEmitter<CardEvent>>(
        request_id: String,
        prompt: Entity<P>,
        above_draft: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ShownPrompt {
        let asked = request_id.clone();
        let events = cx.subscribe_in(
            &prompt,
            window,
            move |this, _, event, window, cx| match event {
                CardEvent::Answered(decision) => {
                    this.answer(&asked, decision.clone(), window, cx);
                }
                CardEvent::Typed(text) => this.write_from_card(text, window, cx),
            },
        );
        ShownPrompt {
            request_id,
            focus: prompt.focus_handle(cx),
            view: prompt.into(),
            above_draft,
            _events: events,
        }
    }

    fn prompt_focused(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        self.prompt
            .as_ref()
            .is_some_and(|prompt| prompt.focus.contains_focused(window, cx))
    }
}
