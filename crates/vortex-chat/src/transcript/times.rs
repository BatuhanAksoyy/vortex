//! When each entry began, and when a tool call ended: seen as it came, or as
//! a stored conversation tells it. An entry it does not tell of has no time.

use std::{collections::HashMap, time::SystemTime};

use super::{Entry, EntryId, Transcript};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    pub began: SystemTime,
    pub ended: Option<SystemTime>,
}

#[derive(Default)]
pub(super) struct Timeline(HashMap<EntryId, Times>);

impl Timeline {
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn end(&mut self, id: EntryId, at: Option<SystemTime>) {
        if let Some(times) = self.0.get_mut(&id) {
            times.ended = at;
        }
    }
}

impl Transcript {
    pub fn times(&self, id: EntryId) -> Option<Times> {
        self.times.0.get(&id).copied()
    }

    /// Dates the entry about to be listed as `id`.
    pub(super) fn date(&mut self, id: EntryId, entry: &Entry) {
        let began = match entry {
            Entry::User(message) => message.sent_at,
            // Dated as it was made, which used up what was said of it.
            Entry::Text { at, .. } => *at,
            _ => self.dating.next(),
        };
        if let Some(began) = began {
            self.times.0.insert(id, Times { began, ended: None });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use vortex_agent::{AgentEvent, PastMessage, ToolCall};

    use super::*;

    fn call() -> AgentEvent {
        AgentEvent::ToolCall(ToolCall {
            id: "t1".into(),
            name: "Bash".into(),
            input: serde_json::json!({}),
            parent: None,
        })
    }

    fn result() -> AgentEvent {
        AgentEvent::ToolResult {
            id: "t1".into(),
            output: String::new(),
            pictures: Vec::new(),
            is_error: false,
            patch: Vec::new(),
        }
    }

    fn times_of(transcript: &Transcript) -> Option<Times> {
        transcript.entry(0).and_then(|(id, _)| transcript.times(id))
    }

    #[test]
    fn a_command_seen_run_is_dated_from_its_start_to_its_end() {
        let mut transcript = Transcript::default();
        transcript.apply(call());
        let running = times_of(&transcript).expect("dated");
        assert_eq!(running.ended, None);
        transcript.apply(result());
        let done = times_of(&transcript).expect("dated");
        assert_eq!(done.began, running.began);
        assert!(done.ended.is_some());
    }

    #[test]
    fn a_stored_command_has_the_times_it_was_stored_with_or_none() {
        let began = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let ended = began + Duration::from_secs(90);
        let mut transcript = Transcript::default();
        transcript.restore(vec![
            PastMessage::Agent(AgentEvent::Stamp(began)),
            PastMessage::Agent(call()),
            PastMessage::Agent(AgentEvent::Stamp(ended)),
            PastMessage::Agent(result()),
        ]);
        let expected = Times {
            began,
            ended: Some(ended),
        };
        assert_eq!(times_of(&transcript), Some(expected));
        transcript.restore(vec![PastMessage::Agent(call())]);
        assert_eq!(times_of(&transcript), None, "not made up");
    }
}
