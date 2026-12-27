//! The permission and question cards shown while a request waits for the
//! user: in place of an empty composer, or above one that holds a draft.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, EventEmitter, Focusable, Window,
    component::message_scroller::MessageScrollerState,
};
use vortex_agent::{
    Decision, PermissionMode, PermissionRequest, Refusals, Remember, SessionCommand,
};

use super::{ChatEvent, ChatView, ShownPrompt};
use crate::{
    permission_prompt::{Asker, CardEvent, PermissionPrompt},
    question_prompt::QuestionPrompt,
    transcript::Status,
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
        let words = self.words_unheard(&decision);
        if matches!(decision, Decision::AllowAlways(_))
            && request.remember == Some(Remember::AcceptEdits)
        {
            self.agent.edits_allowed();
        }
        // A plan is asked about once its turn has ended; agreed to, it is
        // the next one.
        let starts = decision == Decision::Allow && request.is_plan();
        self.send_command(SessionCommand::Permission {
            request_id: request.id,
            decision,
        });
        if starts && self.status() != Status::Running {
            self.transcript.start_running();
            self.sync_spinner(cx);
            self.write_notes(false, cx);
            cx.emit(ChatEvent::TurnStarted);
        }
        if let Some(words) = words {
            self.send_refusal_words(&words, window, cx);
        }
        self.sync_prompt(window, cx);
        cx.notify();
    }

    /// Agrees to the plan asked about, which goes on in `mode`.
    pub(super) fn agree_to_plan(
        &mut self,
        request_id: &str,
        mode: PermissionMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.agent.agree_to_plan(mode);
        // Its turn ended with the plan, so this answer starts the next one,
        // which takes the mode it starts in. A turn that waits for the
        // answer leaves plan mode by itself, and is then asked for this one.
        if self.status() != Status::Running {
            self.send_command(SessionCommand::SetMode(mode));
        }
        self.answer(request_id, Decision::Allow, window, cx);
    }

    /// What the user said as they turned a request down, when the agent
    /// does not hear it with the refusal.
    fn words_unheard(&mut self, decision: &Decision) -> Option<String> {
        let Decision::Deny { feedback } = decision else {
            return None;
        };
        self.transcript.refused();
        let heard = self.backend.features().refusals == Refusals::Heard;
        feedback.clone().filter(|_| !heard)
    }

    /// Who asks, when it is a subagent, and how many requests wait.
    pub(crate) fn request_origin(&self, request: &PermissionRequest) -> Option<String> {
        let asker = self.transcript.asker(request);
        let asker = asker.map(|agent| format!("From the subagent “{}”", agent.description));
        let waiting = self.transcript.pending_count();
        let place = (waiting > 1).then(|| format!("1 of {waiting} waiting for you"));
        let parts: Vec<String> = asker.into_iter().chain(place).collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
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
        // The row of the change asked about leaves its lines to the card.
        self.scroller.update(cx, MessageScrollerState::remeasure);
        let has_draft = !self.composer.read(cx).value().is_empty();
        let answering = self.prompt_focused(window, cx);
        let in_composer = self.composer.read(cx).focus_handle(cx).is_focused(window);
        self.prompt = pending.cloned().map(|request| {
            let request_id = request.id.clone();
            if request.questions.is_empty() {
                let asker = Asker {
                    root: &self.cwd,
                    agent: self.agent_short_name(),
                    unasked: self.agent.unasked_after_plan(),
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
                None => self.focus_handle(cx),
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
                CardEvent::Planned(mode) => this.agree_to_plan(&asked, *mode, window, cx),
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
