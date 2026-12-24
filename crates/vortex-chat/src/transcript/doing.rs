//! What the agent is in the middle of, which no entry says: waiting for its
//! server, and what a command still running printed so far.

use std::collections::HashMap;

use serde_json::Value;
use vortex_agent::{AgentEvent, Message, Retry};

use super::{Change, Entry, EntryId, Holder, Status, Tone, Transcript};

/// How much of a running command's output is kept: its end, as the whole
/// comes once it is done.
const MAX_PRINTED: usize = 64 * 1024;

#[derive(Default)]
pub(super) struct Doing {
    /// The server did not answer; the agent waits to ask again.
    retrying: Option<Retry>,
    /// The last request was turned down and the agent did nothing since.
    pub(super) refused: bool,
    /// What each tool call still running printed, by its entry.
    pub(super) printed: HashMap<EntryId, String>,
}

/// The notice of a turn that failed.
pub struct Failure<'a> {
    pub id: EntryId,
    pub text: &'a str,
    pub tone: Tone,
    /// Something was told after it, such as a change of account.
    pub moved_on: bool,
}

impl Transcript {
    /// What the agent waits for as its server did not answer.
    pub fn retrying(&self) -> Option<&Retry> {
        self.doing.retrying.as_ref()
    }

    /// What the call of entry `id` printed so far, while it runs.
    pub fn printed(&self, id: EntryId) -> &str {
        self.doing.printed.get(&id).map_or("", String::as_str)
    }

    /// The user turned a request down.
    pub fn refused(&mut self) {
        self.doing.refused = true;
    }

    /// The failure the last turn ended with; `None` once the user went on.
    pub fn failure(&self) -> Option<Failure<'_>> {
        let since = self.entries.iter().rev();
        let mut since = since.take_while(|(_, entry)| !matches!(entry, Entry::User(_)));
        let mut moved_on = false;
        since.find_map(|(id, entry)| {
            if let Entry::Notice {
                text,
                tone: tone @ (Tone::Failure | Tone::Stopped),
            } = entry
            {
                return Some(Failure {
                    id: *id,
                    text,
                    tone: *tone,
                    moved_on,
                });
            }
            moved_on = true;
            None
        })
    }

    /// Whether the agent wrote or did something since the last message.
    pub fn did_work(&self) -> bool {
        let since = self.entries.iter().rev();
        let mut since = since.take_while(|(_, entry)| !matches!(entry, Entry::User(_)));
        since.any(|(_, entry)| {
            matches!(
                entry,
                Entry::Text { .. } | Entry::Tool { .. } | Entry::Subagent
            )
        })
    }

    /// The last message the user sent.
    pub fn last_message(&self) -> Option<&Message> {
        self.entries
            .iter()
            .rev()
            .find_map(|(_, entry)| match entry {
                Entry::User(message) => Some(message),
                _ => None,
            })
    }

    pub(super) fn follow_doing(&mut self, event: &AgentEvent) {
        match event {
            AgentEvent::Retrying(retry) => {
                // One agent tries again before it says its turn began.
                if self.status == Status::Running {
                    self.doing.retrying = Some(*retry);
                }
            }
            AgentEvent::TextDelta { .. }
            | AgentEvent::ThinkingDelta { .. }
            | AgentEvent::ThinkingTokens(_)
            | AgentEvent::ToolCall(_)
            | AgentEvent::PromptTokens(_) => {
                self.doing.retrying = None;
                self.doing.refused = false;
            }
            AgentEvent::TurnEnded(_) | AgentEvent::Exited { .. } => {
                self.doing.retrying = None;
                self.doing.printed.clear();
            }
            _ => {}
        }
    }

    pub(super) fn tool_printed(&mut self, id: &str, text: &str) -> Change {
        let Some((row, entry)) = self.row_of_call(id) else {
            return Change::default();
        };
        let printed = self.doing.printed.entry(entry).or_default();
        printed.push_str(text);
        if let Some(over) = printed.len().checked_sub(MAX_PRINTED) {
            let cut = printed.ceil_char_boundary(over);
            printed.drain(..cut);
        }
        Change {
            updated: Some(row),
            appended: 0,
        }
    }

    pub(super) fn tool_was_given(&mut self, id: &str, given: Value) -> Change {
        let Some((row, _)) = self.row_of_call(id) else {
            return Change::default();
        };
        if let Some((_, Entry::Tool { call, .. })) = self.entries.get_mut(row) {
            call.input = given;
        }
        Change {
            updated: Some(row),
            appended: 0,
        }
    }

    /// The row a call of the main agent's shows in, and its entry.
    fn row_of_call(&self, id: &str) -> Option<(usize, EntryId)> {
        let place = self.tools.get(id)?;
        let on_a_row = matches!(place.holder, Holder::Row);
        let (entry, _) = self.entries.get(place.row).filter(|_| on_a_row)?;
        Some((place.row, *entry))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use vortex_agent::{RetryCause, ToolCall, TurnOutcome};

    use super::*;

    fn retry() -> AgentEvent {
        AgentEvent::Retrying(Retry {
            cause: RetryCause::Busy,
            attempt: 1,
            of: Some(5),
            at: None,
        })
    }

    #[test]
    fn a_wait_for_the_server_ends_as_the_agent_goes_on() {
        let mut transcript = Transcript::default();
        transcript.apply(retry());
        assert_eq!(transcript.retrying(), None, "nothing runs");
        transcript.push_user("go".into());
        transcript.apply(retry());
        assert!(transcript.retrying().is_some());
        transcript.apply(AgentEvent::ThinkingTokens(1));
        assert_eq!(transcript.retrying(), None);
        transcript.apply(retry());
        transcript.apply(AgentEvent::TurnEnded(TurnOutcome::Completed));
        assert_eq!(transcript.retrying(), None);
    }

    #[test]
    fn a_running_call_keeps_what_it_printed_until_it_is_done() {
        let mut transcript = Transcript::default();
        transcript.apply(AgentEvent::ToolCall(ToolCall {
            id: "t1".into(),
            name: "Bash".into(),
            input: json!({}),
            parent: None,
        }));
        let print = |text: &str| AgentEvent::ToolOutput {
            id: "t1".into(),
            text: text.into(),
        };
        transcript.apply(print("a\n"));
        let change = transcript.apply(print("b\n"));
        assert_eq!(change.updated, Some(0));
        let (id, _) = transcript.entry(0).unwrap();
        assert_eq!(transcript.printed(id), "a\nb\n");
        let more = "é".repeat(MAX_PRINTED);
        transcript.apply(print(&more));
        assert!(transcript.printed(id).len() <= MAX_PRINTED);
        transcript.apply(AgentEvent::ToolResult {
            id: "t1".into(),
            output: "all".into(),
            pictures: Vec::new(),
            is_error: false,
            patch: Vec::new(),
        });
        assert_eq!(transcript.printed(id), "");
    }
}
