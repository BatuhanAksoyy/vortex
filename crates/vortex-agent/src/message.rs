//! What the user sends, and the pictures that travel in messages and tool
//! output.

use std::{path::PathBuf, sync::Arc, time::SystemTime};

/// A picture in a message or in a tool's output, as its file holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// E.g. `image/png`.
    pub media_type: String,
    pub data: Arc<[u8]>,
}

/// A message to the agent: text, with pictures and files attached.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    /// Shown to the model as they are.
    pub pictures: Vec<Picture>,
    /// Named for the agent to read; their contents are not sent.
    pub files: Vec<PathBuf>,
    /// When the user sent it, once known: the chat stamps what it sends,
    /// and a stored conversation tells when its messages were sent. Not
    /// sent to the agent.
    pub sent_at: Option<SystemTime>,
}

impl Message {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.pictures.is_empty() && self.files.is_empty()
    }
}

/// `text`, a message the user sent while the agent works, worded so the
/// agent hands it to a subagent in the background and carries on with its
/// own task; `how` tells it how its harness starts one.
#[must_use]
pub fn aside(how: &str, text: &str) -> String {
    format!(
        "{ASIDE_START}{how}, and do not wait for it; then carry on with your own task as \
         before.{ASIDE_END}{text}"
    )
}

const ASIDE_START: &str = "The user sent this while you work. Before your next step, ";
const ASIDE_END: &str = " The task:\n\n";

/// What the user wrote in `text`, a message as the agent was sent it: a
/// stored conversation has the words [`aside`] put around it too.
#[must_use]
pub fn as_written(text: &str) -> &str {
    let around = text.strip_prefix(ASIDE_START);
    let written = around.and_then(|text| text.split_once(ASIDE_END));
    written.map_or(text, |(_, written)| written)
}

impl From<String> for Message {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_handed_on_reads_as_it_was_written() {
        let sent = aside("start a subagent", "Fix it. The task:\n\nall of it");
        assert_eq!(as_written(&sent), "Fix it. The task:\n\nall of it");
        assert_eq!(as_written("Fix it."), "Fix it.");
    }
}
