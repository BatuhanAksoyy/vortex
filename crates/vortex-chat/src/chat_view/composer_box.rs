//! The composer's text box: what typing in it and sending from it does,
//! and the message the agent predicts, shown in it while it is empty and
//! taken with Tab.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, Subscription, Window,
    component::input::{InputEvent, TextareaState},
};

use vortex_agent::AgentEvent;

use super::ChatView;

const MAX_ROWS: usize = 10;
/// The key that sends where Enter breaks the line.
const SENDING_CHORD: &str = if cfg!(target_os = "macos") {
    "⌘Enter"
} else {
    "Ctrl+Enter"
};

/// What the empty composer shows, naming the agent as the chat does; all of
/// it fits in a narrow chat when `short`.
fn placeholder(agent: &str, short: bool) -> String {
    if short {
        format!("Ask {agent}…")
    } else {
        format!("Ask {agent} to edit, explain or run something…")
    }
}

pub(super) fn new_composer(
    harness: &str,
    window: &mut Window,
    cx: &mut Context<ChatView>,
) -> Entity<TextareaState> {
    cx.new(|cx| {
        let mut state = TextareaState::new(window, cx)
            .auto_grow(1, MAX_ROWS)
            .placeholder(placeholder(super::agent_switch::short_name(harness), false));
        state.set_submit_on_enter(true, cx);
        state
    })
}

/// What the box does as the user types and sends.
#[derive(Default)]
pub(super) struct Typing {
    /// The message the agent predicts the user sends next, offered while
    /// the box is empty.
    pub(super) suggestion: Option<String>,
    /// Enter breaks the line rather than send.
    breaks_lines: bool,
    /// The placeholder is the one for a narrow chat.
    short: bool,
    pub(super) mentions: super::mention_menu::MentionMenu,
}

impl ChatView {
    /// Whether Enter sends the message; where it does not, it breaks the
    /// line, and Ctrl or Cmd with it sends.
    pub fn set_enter_sends(&mut self, sends: bool, cx: &mut Context<Self>) {
        self.composer
            .update(cx, |composer, cx| composer.set_submit_on_enter(sends, cx));
        if self.typing.breaks_lines == sends {
            self.typing.breaks_lines = !sends;
            cx.notify();
        }
    }

    /// The key that sends the message.
    pub(super) const fn sending_key(&self) -> &'static str {
        if self.typing.breaks_lines {
            SENDING_CHORD
        } else {
            "Enter"
        }
    }

    pub(super) fn follow_composer(
        composer: &Entity<TextareaState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(composer, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter {
                shift: false,
                secondary,
            } if *secondary || !this.typing.breaks_lines => this.send(window, cx),
            InputEvent::Change => {
                // Typing a message puts the picker away; the text box
                // emptying as a command runs leaves it open.
                if this.composer.read(cx).value().is_empty() {
                    this.drop_edited_place();
                } else {
                    this.close_model_picker(cx);
                }
                this.sync_slash_menu(cx);
                this.sync_mentions(cx);
                this.keep_draft_soon(cx);
            }
            _ => {}
        })
    }

    pub(super) fn update_suggestion(
        &mut self,
        event: &AgentEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            AgentEvent::PromptSuggestion(suggestion) => {
                self.suggest(suggestion.clone(), window, cx);
            }
            // A model request starts a turn, also one the user did not.
            AgentEvent::ConversationReset
            | AgentEvent::Exited { .. }
            | AgentEvent::PromptTokens(_) => {
                self.drop_suggestion(window, cx);
            }
            _ => {}
        }
    }

    /// Offers `suggestion` in the composer. Typing only hides it behind the
    /// text, so a mistyped key cleared away brings it back.
    fn suggest(&mut self, suggestion: String, window: &mut Window, cx: &mut Context<Self>) {
        let shown = format!("{suggestion}  (Tab to use)");
        self.composer.update(cx, |composer, cx| {
            composer.set_placeholder(shown, window, cx);
        });
        self.typing.suggestion = Some(suggestion);
    }

    pub(super) fn drop_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing.suggestion.take().is_some() {
            self.name_agent_in_composer(window, cx);
        }
    }

    /// Puts back the placeholder that names the chat's agent.
    pub(super) fn name_agent_in_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typing.short = self.fit.is_compact();
        let shown = placeholder(self.agent_short_name(), self.typing.short);
        self.composer.update(cx, |composer, cx| {
            composer.set_placeholder(shown, window, cx);
        });
    }

    /// Has the placeholder fit the chat's width.
    pub(super) fn fit_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing.short != self.fit.is_compact() && self.typing.suggestion.is_none() {
            self.name_agent_in_composer(window, cx);
        }
    }

    /// Puts the suggestion in the composer to send or change; `false` when
    /// none is offered or something typed hides it.
    pub(super) fn take_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.composer.read(cx).value().is_empty() {
            return false;
        }
        let Some(suggestion) = self.typing.suggestion.clone() else {
            return false;
        };
        self.drop_suggestion(window, cx);
        self.show_in_composer(&suggestion, window, cx);
        true
    }
}
