//! Turns that are not under way yet, and what waits for one: a turn is
//! asked for, and only once Codex says that it started can it be stopped or
//! take another message.

use serde_json::{Value, json};
use vortex_agent::{AgentEvent, Message, TurnOutcome};

use crate::translate::{Step, Translator};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Beginning {
    #[default]
    No,
    /// Asked for; Codex did not say yet that it started.
    Asked,
    /// Asked for, and to be stopped as soon as it starts.
    Unwanted,
}

impl Translator {
    pub(crate) fn turn_asked(&mut self) {
        if self.turn.is_none() {
            self.beginning = Beginning::Asked;
        }
    }

    /// Stops the turn under way, or the one that is about to be.
    pub(crate) fn stop(&mut self) -> Step {
        if self.thread.is_none() && !self.queued.is_empty() {
            self.queued.clear();
            return Step {
                events: vec![AgentEvent::TurnEnded(TurnOutcome::Interrupted)],
                ..Step::default()
            };
        }
        if self.beginning == Beginning::Asked {
            // Codex knows no turn to stop until then.
            self.beginning = Beginning::Unwanted;
        }
        Step {
            out: self.interrupt().into_iter().collect(),
            ..Step::default()
        }
    }

    fn interrupt(&mut self) -> Option<Value> {
        let params = json!({ "threadId": self.thread.clone()?, "turnId": self.turn.clone()? });
        Some(self.ask("turn/interrupt", params))
    }

    /// Has `message`, which the turn under way refused, go once that turn
    /// ends, or now if it did: a review and a compaction take none.
    pub(crate) fn send_after(&mut self, message: Message) -> Step {
        if self.turn.is_none() && self.beginning == Beginning::No {
            return self.send(&message, false);
        }
        self.queued.push(message);
        Step::default()
    }

    /// The end of the turn under way. With a message that waits for it, the
    /// work goes on and nothing ended yet; a turn that was stopped or failed
    /// takes it along, which is said, as the chat shows it as sent.
    pub(crate) fn ends(&mut self, outcome: TurnOutcome) -> Vec<AgentEvent> {
        if outcome == TurnOutcome::Completed && !self.queued.is_empty() {
            return Vec::new();
        }
        let unsent = std::mem::take(&mut self.queued).into_iter();
        let unsent = unsent.map(|message| {
            let said = message.text;
            AgentEvent::Note(format!("Not sent, as the turn ended before it: {said}"))
        });
        unsent.chain([AgentEvent::TurnEnded(outcome)]).collect()
    }

    /// What was waiting for the turn to start or to end.
    pub(crate) fn due(&mut self) -> Vec<Value> {
        if self.turn.is_some() {
            let stop = std::mem::take(&mut self.beginning) == Beginning::Unwanted;
            return (stop.then(|| self.interrupt()).flatten().into_iter()).collect();
        }
        if self.thread.is_none() || self.beginning != Beginning::No {
            return Vec::new();
        }
        let waiting = std::mem::take(&mut self.queued).into_iter();
        waiting
            .flat_map(|message| self.send(&message, false).out)
            .collect()
    }
}
