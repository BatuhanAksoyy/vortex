//! When the turn that runs began, for a clock that counts it.

use std::time::SystemTime;

use super::{Change, Status, Transcript};
use crate::escape_codes;
use vortex_agent::AgentEvent;

impl Transcript {
    pub(super) fn apply_session_event(&mut self, event: AgentEvent) -> Change {
        match event {
            // The agent went on by itself, e.g. to take a subagent's report
            // after the turn that started it ended. Only the main
            // conversation's requests are reported.
            AgentEvent::PromptTokens(_) if self.status == Status::Idle => {
                self.start_running();
                Change::default()
            }
            AgentEvent::TurnTook { .. } | AgentEvent::Recap(_) => self.sum_up(event),
            AgentEvent::TurnEnded(outcome) => self.end_turn(outcome),
            AgentEvent::Ready(_) | AgentEvent::Started { .. } if self.status == Status::Ended => {
                self.status = Status::Idle;
                Change::default()
            }
            AgentEvent::Exited { error } => {
                self.exit(error.map(|error| escape_codes::without(&error).into_owned()))
            }
            _ => Change::default(),
        }
    }

    /// Marks a turn as running; one already running keeps the time it began.
    pub fn start_running(&mut self) {
        if self.status != Status::Running {
            self.running_since = Some(SystemTime::now());
        }
        self.status = Status::Running;
    }

    /// When the running turn began; `None` while nothing runs.
    #[must_use]
    pub fn running_since(&self) -> Option<SystemTime> {
        self.running_since
            .filter(|_| self.status == Status::Running)
    }
}

#[cfg(test)]
mod tests {
    use vortex_agent::{AgentEvent, TurnOutcome};

    use super::*;

    #[test]
    fn a_turn_keeps_the_time_it_began_until_it_ends() {
        let mut transcript = Transcript::default();
        assert_eq!(transcript.running_since(), None);
        transcript.push_user("go".into());
        let began = transcript.running_since();
        assert!(began.is_some());
        // A message sent meanwhile waits for the turn; it does not restart it.
        transcript.push_user("and also".into());
        assert_eq!(transcript.running_since(), began);
        transcript.apply(AgentEvent::TurnEnded(TurnOutcome::Completed));
        assert_eq!(transcript.running_since(), None);
    }
}
