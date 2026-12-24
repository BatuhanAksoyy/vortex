//! What the transcript lists: one entry per message, thought, tool call or
//! notice.

use std::time::Duration;

use vortex_agent::{BlockKey, Hunk, Message, Picture, ToolCall};

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    User(Message),
    Text {
        block: BlockKey,
        text: String,
        /// When it began: when it was seen to, or when a stored conversation
        /// says; none when a stored one does not.
        at: Option<std::time::SystemTime>,
    },
    Thinking {
        block: BlockKey,
        /// A summary of the thought, as the CLI sends it.
        text: String,
        /// About how many tokens the model thought.
        tokens: u64,
        /// How long it thought, once it is done.
        took: Option<Duration>,
    },
    Tool {
        call: ToolCall,
        result: Option<ToolResult>,
    },
    /// The call that started a subagent, once the agent reports it running;
    /// the subagent has the entry's id.
    Subagent,
    Notice {
        text: String,
        tone: Tone,
    },
}

/// How a notice reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// Said in passing.
    #[default]
    Plain,
    /// Something beside the turn went wrong, which goes on.
    Warning,
    /// What the user asked of Vortex or the agent was not done.
    Error,
    /// The turn or the agent's process failed; the row offers what to do.
    Failure,
    /// The session was closed before the turn ended; the row offers to go
    /// on with it.
    Stopped,
}

impl Tone {
    pub fn is_error(self) -> bool {
        matches!(self, Self::Error | Self::Failure)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolResult {
    pub output: String,
    pub pictures: Vec<Picture>,
    pub is_error: bool,
    /// How a file tool changed the file, as `git diff` shows it.
    pub patch: Vec<Hunk>,
}
