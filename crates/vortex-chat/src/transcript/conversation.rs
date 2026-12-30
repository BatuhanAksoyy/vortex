//! What happens to the conversation as a whole: emptied, or compacted, which
//! the agent's own transcript no longer shows, so a line says so.

use vortex_agent::{AgentEvent, Compaction, PastMessage, as_written};

use super::{Change, Entry, Status, Tone, ToolResult, Transcript};
use crate::agent_state::tokens;

/// Who asked for a compaction, which its line says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum CompactionCause {
    /// The user, or the agent when its context filled.
    #[default]
    Other,
    /// The chat, because the conversation sat idle until its cache was nearly gone.
    Idle,
}

/// How a text is told the time it began.
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum Dating {
    /// It is seen coming in: now.
    #[default]
    Live,
    /// A stored conversation is laid out: what it said of the next text,
    /// and nothing for one it did not date.
    Restoring(Option<std::time::SystemTime>),
}

impl Dating {
    pub(super) fn next(&mut self) -> Option<std::time::SystemTime> {
        match self {
            Self::Live => Some(std::time::SystemTime::now()),
            Self::Restoring(at) => at.take(),
        }
    }
}

impl Transcript {
    /// Starts over with a stored conversation; nothing is running.
    pub fn restore(&mut self, messages: Vec<PastMessage>) {
        self.clear();
        self.dating = Dating::Restoring(None);
        for message in messages {
            match message {
                PastMessage::User(mut message) => {
                    let written = as_written(&message.text).to_owned();
                    message.text = written;
                    self.push(Entry::User(message));
                }
                PastMessage::Agent(event) => {
                    self.apply(event);
                }
            }
        }
        self.dating = Dating::Live;
        self.status = Status::Idle;
    }

    /// Ends the tool calls a session closed on left without a result.
    pub fn close_unfinished(&mut self) {
        for (_, entry) in &mut self.entries {
            if let Entry::Tool {
                result: result @ None,
                ..
            } = entry
            {
                *result = Some(ToolResult {
                    output: "Not done: the session was closed first".to_owned(),
                    pictures: Vec::new(),
                    is_error: true,
                    patch: Vec::new(),
                });
            }
        }
    }

    /// The next compaction is one the chat asked for because it sat idle, which its line says.
    pub fn expect_idle_compaction(&mut self, expected: bool) {
        self.compaction_cause = if expected {
            CompactionCause::Idle
        } else {
            CompactionCause::default()
        };
    }

    pub(super) fn reshape(&mut self, event: &AgentEvent) -> Change {
        match *event {
            AgentEvent::ConversationReset => {
                self.clear();
                Change::default()
            }
            AgentEvent::Stamp(at) => {
                if let Dating::Restoring(next) = &mut self.dating {
                    *next = Some(at);
                }
                Change::default()
            }
            AgentEvent::Compacting(compacting) => {
                self.compacting = compacting;
                Change::default()
            }
            AgentEvent::Compacted(compaction) => {
                self.compacting = false;
                let idle = std::mem::take(&mut self.compaction_cause) == CompactionCause::Idle;
                self.push_notice(line(compaction, idle))
            }
            AgentEvent::CompactFailed => {
                self.compacting = false;
                self.compaction_cause = CompactionCause::default();
                self.notice("The session could not be compacted".to_owned(), Tone::Error)
            }
            _ => Change::default(),
        }
    }
}

/// `Conversation compacted · 180k → 12k tokens`.
fn line(compaction: Compaction, idle: bool) -> String {
    let how = if idle {
        "Session compacted while idle, before the prompt cache expired"
    } else if compaction.automatic {
        "Context full: session compacted automatically"
    } else {
        "Session compacted"
    };
    let size = match compaction.after {
        // A stored conversation does not always say how much there was.
        _ if compaction.before == 0 => return how.to_owned(),
        Some(after) => format!("{} → {} tokens", tokens(compaction.before), tokens(after)),
        None => format!("{} tokens summarized", tokens(compaction.before)),
    };
    format!("{how} · {size}")
}

#[cfg(test)]
mod tests {
    use vortex_agent::TurnOutcome;

    use super::*;

    #[test]
    fn a_compaction_shows_while_it_runs_and_leaves_a_line() {
        let mut transcript = Transcript::default();
        transcript.apply(AgentEvent::Compacting(true));
        transcript.apply(AgentEvent::Compacting(true));
        assert!(transcript.compacting());
        transcript.apply(AgentEvent::Compacting(false));
        transcript.apply(AgentEvent::Compacted(Compaction {
            automatic: true,
            before: 180_400,
            after: Some(12_000),
        }));
        assert!(!transcript.compacting());
        assert!(matches!(
            transcript.entry(0),
            Some((_, Entry::Notice { text, tone: Tone::Plain }))
                if text == "Context full: session compacted automatically · 180.4k → 12k tokens"
        ));
        transcript.apply(AgentEvent::Compacting(true));
        transcript.apply(AgentEvent::TurnEnded(TurnOutcome::Interrupted));
        assert!(!transcript.compacting(), "an ended turn compacts no more");
    }

    #[test]
    fn a_compaction_the_chat_asked_for_while_idle_says_so_once() {
        let mut transcript = Transcript::default();
        let compaction = Compaction {
            automatic: false,
            before: 250_000,
            after: Some(10_000),
        };
        transcript.expect_idle_compaction(true);
        transcript.apply(AgentEvent::Compacted(compaction));
        transcript.apply(AgentEvent::Compacted(compaction));
        let says = |index| match transcript.entry(index) {
            Some((_, Entry::Notice { text, .. })) => text.clone(),
            _ => String::new(),
        };
        assert_eq!(
            says(0),
            "Session compacted while idle, before the prompt cache expired · 250k → 10k tokens"
        );
        assert_eq!(says(1), "Session compacted · 250k → 10k tokens");
    }
}
