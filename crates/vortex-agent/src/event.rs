//! What an agent tells of its session as it goes.

use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::{
    BlockKey, ContextUsage, Effort, Hooks, Hunk, McpServer, ModelOption, PermissionMode,
    PermissionRequest, Picture, PromptTokens, Retry, SessionInfo, Skill, SlashCommand, SpentTokens,
    Step, SubagentEvent, ToolCall, Usage,
};

#[derive(Clone, Debug, PartialEq)]
pub enum AgentEvent {
    /// When a stored conversation says the next text was written.
    Stamp(SystemTime),
    Started {
        session_id: String,
        model: String,
        /// The version of the CLI the process runs, when it says.
        cli_version: Option<String>,
    },
    TextDelta {
        block: BlockKey,
        text: String,
    },
    ThinkingDelta {
        block: BlockKey,
        text: String,
    },
    /// About how many more tokens the model thought, for the thinking under
    /// way. The words of a thought are a summary; its tokens are not.
    ThinkingTokens(u64),
    /// How many tokens the thought in the message `message_id` took, as the
    /// agent counted once it was done; for an agent that gives no estimate
    /// as it thinks.
    ThoughtTokens {
        message_id: String,
        tokens: u64,
    },
    /// How long the model thought in the message `message_id`.
    ThinkingTime {
        message_id: String,
        duration: Duration,
    },
    ToolCall(ToolCall),
    /// A subagent's own tool calls and results come as `ToolCall` and
    /// `ToolResult`, with the subagent's call as their parent.
    Subagent(SubagentEvent),
    ToolResult {
        id: String,
        output: String,
        /// Pictures the tool returned, such as an image file it read.
        pictures: Vec<Picture>,
        is_error: bool,
        /// How a file tool changed the file, hunk by hunk; empty for other
        /// tools and for a new file.
        patch: Vec<Hunk>,
    },
    /// More of what call `id` printed, while it runs.
    ToolOutput {
        id: String,
        text: String,
    },
    /// What call `id` was given, told again now that the agent knows more.
    ToolInput {
        id: String,
        input: Value,
    },
    PermissionRequest(PermissionRequest),
    /// The agent's server did not answer, and the agent asks again.
    Retrying(Retry),
    /// Something beside the turn went wrong, such as an MCP server that did
    /// not start.
    Warning(String),
    /// Something the agent tells the user in passing.
    Note(String),
    Ready(SessionInfo),
    /// The model in use changed; carries the concrete model id.
    ModelChanged(String),
    /// The models the user can pick from, as the agent now lists them.
    ModelsChanged(Vec<ModelOption>),
    ModeChanged(PermissionMode),
    /// The effort the next request runs with; `None` when the model takes
    /// none.
    EffortChanged(Option<Effort>),
    /// A model request of the conversation started; how its prompt was
    /// read. Subagents' requests are not reported.
    PromptTokens(PromptTokens),
    /// Tokens the model wrote in the request under way, thinking included.
    OutputTokens(u64),
    /// Everything the conversation spent so far, subagents included; comes
    /// as a turn ends.
    SpentTokens(SpentTokens),
    /// The last request of the conversation a session resumes, as the agent
    /// stored it, so the prompt cache shows before anything is sent.
    PastPromptTokens {
        tokens: PromptTokens,
        at: SystemTime,
    },
    ContextUsage(ContextUsage),
    /// Usage limits, both when asked for and as the agent reports them
    /// during a turn.
    Usage(Usage),
    /// A model or mode change was refused; the message says why.
    CommandFailed(String),
    /// The slash commands on offer changed, e.g. after skills were loaded.
    CommandsChanged(Vec<SlashCommand>),
    /// The skills the agent can load, with how each is offered.
    Skills(Vec<Skill>),
    /// Saving a skill's state failed; the message says why.
    SkillStateFailed {
        name: String,
        error: String,
    },
    /// The MCP servers the session was given.
    McpServers(Vec<McpServer>),
    /// A server may stand otherwise now: the user changed it.
    McpChanged,
    /// The hooks configured for the session, from every source.
    Hooks(Hooks),
    /// A hook edit was saved, or failed with the message given. The agent
    /// may list the change only a moment later.
    HookEdited {
        error: Option<String>,
    },
    /// The agent started over with an empty conversation, e.g. on `/clear`.
    ConversationReset,
    /// The agent began compacting the conversation, or stopped; it may
    /// say it began more than once while it goes on.
    Compacting(bool),
    /// The conversation was compacted: a summary replaced its earlier
    /// messages.
    Compacted(Compaction),
    /// Compacting the conversation failed.
    CompactFailed,
    TurnEnded(TurnOutcome),
    /// How long the turn now ending took; not sent for a slash command the
    /// agent ran itself. `ended_at` is set for a stored turn.
    TurnTook {
        duration: Duration,
        ended_at: Option<SystemTime>,
    },
    /// Where the conversation stands, for a user coming back to it.
    Recap(String),
    /// How many tasks the agent runs in the background now, such as shell
    /// commands it left running; they end with its process.
    BackgroundTasks(usize),
    /// What the agent set itself to do later, which its process keeps: it
    /// does nothing of it once it ends.
    Scheduled(Scheduled),
    /// The steps the agent wrote down for its work, as they stand now.
    Steps(Vec<Step>),
    /// The message the user is likely to send next, predicted after a turn
    /// ends. None comes when the next step is not obvious.
    PromptSuggestion(String),
    /// The agent process is gone; no further events follow.
    Exited {
        error: Option<String>,
    },
}

/// How long an agent waits for what it set itself to do later.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scheduled {
    #[default]
    Nothing,
    /// The last of it is due then.
    Until(SystemTime),
    /// Again and again, until it is told to stop.
    Repeating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compaction {
    /// The context filled up, rather than the user asking.
    pub automatic: bool,
    /// The conversation's tokens before, and after when the agent says.
    pub before: u64,
    pub after: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnOutcome {
    Completed,
    Interrupted,
    Failed(String),
}
