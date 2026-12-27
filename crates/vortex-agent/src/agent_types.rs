//! The kinds of subagents an agent can start, some of them the user's own.

use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentType {
    /// What the agent calls it, and `@agent-<name>` in a message.
    pub name: String,
    /// When the agent is to use it.
    pub description: String,
    /// The model it runs on; `None` for the one the chat runs on.
    pub model: Option<String>,
    /// The tools it may use; empty for all of them.
    pub tools: Vec<String>,
    pub source: TypeSource,
    /// The file that describes it; `None` for one that came with the agent
    /// or a plugin.
    pub file: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TypeSource {
    Project,
    /// The user's own, in every project.
    User,
    #[default]
    Included,
}

/// The kinds with files of their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnTypes {
    pub types: Vec<AgentType>,
    /// The model every subagent runs on whatever its kind says, where the
    /// user set one.
    pub all_on: Option<String>,
}
