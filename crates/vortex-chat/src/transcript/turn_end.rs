//! The lines a turn ends with: why it failed or how long it took, and where
//! the conversation stands for a user coming back to it.

use std::time::{Duration, SystemTime};

use vortex_agent::AgentEvent;

use super::{Change, Entry, Tone, Transcript};
use crate::clock;

const VERBS: &[&str] = &[
    "Brewed",
    "Pondered",
    "Simmered",
    "Crafted",
    "Percolated",
    "Tinkered",
    "Mulled",
    "Worked",
];

impl Transcript {
    pub(super) fn sum_up(&mut self, event: AgentEvent) -> Change {
        match event {
            AgentEvent::TurnTook { duration, ended_at } => {
                let now = SystemTime::now();
                let line = done(self.turns(), duration, ended_at.unwrap_or(now), now);
                self.push_notice(line)
            }
            AgentEvent::Recap(text) => self.push_notice(format!("※ Recap: {text}")),
            _ => Change::default(),
        }
    }

    /// Claude's CLI also says why in the agent's name, just before; the
    /// notice then takes that row's place.
    pub(super) fn fail(&mut self, text: String) -> Change {
        let row = self.entries.len().wrapping_sub(1);
        let said = self.entries.last_mut().map(|(_, entry)| entry);
        let Some(entry) =
            said.filter(|entry| matches!(entry, Entry::Text { text: said, .. } if *said == text))
        else {
            return self.notice(text, Tone::Failure);
        };
        *entry = Entry::Notice {
            text,
            tone: Tone::Failure,
        };
        Change {
            updated: Some(row),
            appended: 0,
        }
    }
}

/// `✻ Brewed for 4m 36s · done 16:28`; the verb changes with the turn.
fn done(turn: usize, took: Duration, at: SystemTime, now: SystemTime) -> String {
    let verb = VERBS[turn % VERBS.len()];
    let (took, at) = (clock::took(took), clock::reset_label(at, now));
    format!("✻ {verb} for {took} · done {at}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_the_agent_also_told_is_shown_once() {
        let mut transcript = Transcript::default();
        let block = vortex_agent::BlockKey {
            message_id: "m".into(),
            index: 0,
        };
        let text = "Out of credits".to_owned();
        transcript.apply(AgentEvent::TextDelta { block, text });
        let failed = vortex_agent::TurnOutcome::Failed("Out of credits".into());
        transcript.apply(AgentEvent::TurnEnded(failed));
        assert_eq!(transcript.len(), 1);
        assert!(matches!(
            transcript.entry(0),
            Some((
                _,
                Entry::Notice {
                    tone: Tone::Failure,
                    ..
                }
            ))
        ));
    }

    #[test]
    fn a_turn_ends_with_how_long_it_took() {
        let mut transcript = Transcript::default();
        transcript.apply(AgentEvent::TurnTook {
            duration: Duration::from_secs(276),
            ended_at: None,
        });
        transcript.apply(AgentEvent::Recap("Next, run the tests.".into()));
        let lines: Vec<&str> = (0..transcript.len())
            .filter_map(|row| match transcript.entry(row) {
                Some((_, Entry::Notice { text, .. })) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            lines[0].starts_with("✻ Brewed for 4m 36s · done "),
            "{lines:?}"
        );
        assert_eq!(lines[1], "※ Recap: Next, run the tests.");
    }
}
