//! Conversations the agent stored, read back for the history list and for
//! reopening one.

use std::{path::PathBuf, time::SystemTime};

use crate::{AgentEvent, Message, Pending};

/// A stored conversation, as the history list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastSession {
    /// What `SessionSpec::resume` takes.
    pub id: String,
    pub title: String,
    pub updated_at: SystemTime,
    /// Open in another client right now; sending to it from here as well
    /// would interleave both conversations.
    pub open_elsewhere: bool,
    /// The harness that stored it, by `AgentBackend::name`; only it can
    /// continue the conversation.
    pub agent: &'static str,
}

/// A stored conversation whose words hold what was searched for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundSession {
    pub id: String,
    /// Some of the words around it, on one line.
    pub snippet: String,
}

/// How a stored conversation is deleted.
pub enum Deletion {
    /// It is these files and folders, which can go to the trash.
    Files(Vec<PathBuf>),
    /// The harness does it once this is polled, for good.
    ForGood(Pending<()>),
}

/// One message of a stored conversation. The agent's side is told as the
/// events a live turn would have sent.
#[derive(Clone, Debug, PartialEq)]
pub enum PastMessage {
    User(Message),
    Agent(AgentEvent),
}

/// How long a harness keeps a conversation not used, which it deletes then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lifespan {
    pub days: u64,
    /// The harness's setting that says so; `None` where it is set somewhere
    /// Vortex does not change it.
    pub setting: Option<String>,
}

/// How many characters of what was said stand before the words found in it,
/// and in all.
const LEAD: usize = 32;
const SNIPPET: usize = 160;

/// Where `text` says `words`, on one line and in any case; `None` when it
/// does not.
#[must_use]
pub fn snippet(text: &str, words: &str) -> Option<String> {
    let line = one_line(text);
    let lower = line.to_lowercase();
    let at = lower.find(&one_line(words).to_lowercase())?;
    // By characters: a letter's lower case may take more bytes.
    let start = lower[..at].chars().count().saturating_sub(LEAD);
    let mut shown: String = line.chars().skip(start).take(SNIPPET).collect();
    if start > 0 {
        shown.insert(0, '…');
    }
    if line.chars().count() > start + SNIPPET {
        shown.push('…');
    }
    Some(shown)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snippet_holds_the_words_found_and_some_around_them() {
        assert_eq!(
            snippet("Retry the\n  Queue", "retry the queue").as_deref(),
            Some("Retry the Queue")
        );
        assert_eq!(snippet("Retry", "queue"), None);
        let long = format!(
            "{} İstanbul KUYRUK {}",
            "before ".repeat(20),
            "after ".repeat(40)
        );
        let found = snippet(&long, "kuyruk").unwrap();
        assert!(found.starts_with('…') && found.ends_with('…'), "{found}");
        assert!(found.contains("İstanbul KUYRUK after"), "{found}");
        assert!(found.chars().count() <= SNIPPET + 2);
    }
}
