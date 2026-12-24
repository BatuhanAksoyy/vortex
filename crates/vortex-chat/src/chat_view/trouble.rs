//! What goes wrong around a turn: the way on a failed one offers, and what
//! the agent warns of beside its work.

use std::collections::HashSet;

use gpui_kit::{App, Context, Global, Window, assets::IconName as Lucide};
use vortex_agent::{AgentEvent, Message, SessionCommand};

use super::ChatView;
use crate::{
    failure,
    transcript::{EntryId, Status, Tone},
};

/// What a failed turn's row offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remedy {
    TryAgain,
    SignIn,
    Compact,
    Continue,
}

impl Remedy {
    pub fn icon(self) -> Lucide {
        match self {
            Self::TryAgain => Lucide::RefreshCw,
            Self::SignIn => Lucide::User,
            Self::Compact => Lucide::Minimize,
            Self::Continue => Lucide::ArrowRight,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TryAgain => "Try Again",
            Self::SignIn => "Sign In…",
            Self::Compact => "Compact and Try Again",
            Self::Continue => "Continue",
        }
    }
}

/// The warnings this run of Vortex told, by harness: every process of one
/// starts with the same.
#[derive(Default)]
struct Told(HashSet<(&'static str, String)>);

impl Global for Told {}

impl ChatView {
    /// The failure the conversation ended with, and what helps; none while
    /// something goes on, or a usage limit would refuse it.
    pub(super) fn remedy(&self) -> Option<(EntryId, Remedy)> {
        let going_on = self.status() == Status::Running || self.waiting().next().is_some();
        if going_on || self.is_limited() {
            return None;
        }
        let failure = self.transcript.failure()?;
        if failure.tone == Tone::Stopped {
            return Some((failure.id, Remedy::Continue));
        }
        let remedy = match failure::kind(failure.text) {
            // Another sign-in was taken up since.
            failure::Kind::SignedOut if failure.moved_on => Remedy::TryAgain,
            failure::Kind::SignedOut => Remedy::SignIn,
            failure::Kind::TooLong => Remedy::Compact,
            failure::Kind::Other => Remedy::TryAgain,
        };
        Some((failure.id, remedy))
    }

    pub(super) fn is_signed_out(&self) -> bool {
        self.agent.is_signed_out() || matches!(self.remedy(), Some((_, Remedy::SignIn)))
    }

    pub(crate) fn apply_remedy(
        &mut self,
        remedy: Remedy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match remedy {
            Remedy::TryAgain => self.try_again(window, cx),
            Remedy::SignIn => self.sign_in_for_turn(window, cx),
            Remedy::Compact => self.compact_and_try_again(window, cx),
            Remedy::Continue => {
                if self.submit(super::handoff::CARRY_ON.into(), window, cx) {
                    self.scroll_to_latest(cx);
                }
            }
        }
    }

    /// Sends what the failed turn was started with again; one that got some
    /// of its work done goes on from there instead.
    pub(super) fn try_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = self.failed_message() else {
            self.ensure_session(window, cx);
            cx.notify();
            return;
        };
        if self.submit(message, window, cx) {
            self.scroll_to_latest(cx);
        }
    }

    fn failed_message(&self) -> Option<Message> {
        if self.transcript.did_work() {
            return Some(super::handoff::CARRY_ON.into());
        }
        let mut message = self.transcript.last_message()?.clone();
        message.sent_at = None;
        Some(message)
    }

    fn compact_and_try_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.failed_message();
        if self.submit("/compact".into(), window, cx)
            && let Some(message) = message
        {
            // Waits for the compaction to end.
            self.submit(message, window, cx);
        }
    }

    /// Opens the accounts with a sign-in under way, or for a harness that
    /// keeps its own, with its ways to sign in.
    pub(super) fn open_sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_accounts_open(true, cx);
        if !self.backend.supports_accounts() {
            return;
        }
        match self.account.clone() {
            Some(id) => self.sign_in_again(&id, window, cx),
            None => self.add_account(self.backend.name(), window, cx),
        }
    }

    fn sign_in_for_turn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_sign_in(window, cx);
        self.accounts_panel.then_try_again = self.accounts_panel.error.is_none();
    }

    /// Tells a warning once in a run of Vortex. One that comes before the
    /// first message, such as of a server that did not start, waits for it:
    /// an untouched chat stays one. `None` when there is nothing to tell now.
    pub(super) fn hold_warning(&mut self, event: AgentEvent, cx: &mut App) -> Option<AgentEvent> {
        let AgentEvent::Warning(text) = event else {
            return Some(event);
        };
        if self.is_blank() {
            self.held_warnings.push(text);
            return None;
        }
        self.is_news(&text, cx).then_some(AgentEvent::Warning(text))
    }

    pub(super) fn tell_held_warnings(&mut self, cx: &mut Context<Self>) {
        for text in std::mem::take(&mut self.held_warnings) {
            if self.is_news(&text, cx) {
                let change = self.transcript.notice(text, Tone::Warning);
                self.apply_change(change, cx);
            }
        }
    }

    fn is_news(&self, text: &str, cx: &mut App) -> bool {
        let told = cx.default_global::<Told>();
        told.0.insert((self.backend.name(), text.to_owned()))
    }

    /// Hands on what the user said as they turned a request down, to an
    /// agent that heard only the refusal.
    pub(super) fn send_refusal_words(
        &mut self,
        words: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use vortex_agent::Refusals;
        let message = Message::from(words);
        let steers = self.backend.features().refusals == Refusals::Steered;
        if !steers || self.status() != Status::Running {
            self.submit(message, window, cx);
        } else if self.send_command(SessionCommand::Steer(message.clone())) {
            let change = self.transcript.push_user(message);
            self.apply_change(change, cx);
        }
    }
}
