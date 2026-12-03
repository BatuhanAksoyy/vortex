//! When the turn that runs began, for a clock that counts it.

use std::time::SystemTime;

use super::{Status, Transcript};

impl Transcript {
    /// Marks a turn as running; one already running keeps the time it began.
    pub(super) fn start_running(&mut self) {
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
