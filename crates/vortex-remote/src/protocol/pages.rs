//! What the pages a phone opens on a session list, each asked for when it is
//! opened.

use serde::{Deserialize, Serialize};

use super::EntryStatus;

/// A commit as a list shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitInfo {
    pub id: String,
    pub subject: String,
    pub author: String,
    /// When it was made, ready to show.
    pub date: String,
    /// The branches and tags pointing at it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
}

/// A process as the desktop's processes page shows it, its figures ready to
/// show; `depth` is how far below the agent it was started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessRow {
    pub pid: u32,
    pub depth: usize,
    /// The program, without its directory.
    pub name: String,
    pub command: String,
    pub cpu: String,
    pub memory: String,
    /// How long it has run.
    pub up: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

/// A file that is not committed, with the lines it gained and lost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    /// From the repository's top.
    pub path: String,
    /// As git's short status marks it: `M`, `A`, `D`, …
    pub letter: String,
    pub added: usize,
    pub removed: usize,
    /// Whether both sides of a merge changed it and it waits to be resolved.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conflicted: bool,
}

/// What a phone may commit and push of a session's repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes {
    pub session: String,
    /// The branch checked out; empty on none.
    pub branch: String,
    pub files: Vec<ChangedFile>,
    /// Commits that are here and not where the branch is pushed to; none are
    /// counted for a branch that was never pushed.
    #[serde(default)]
    pub ahead: usize,
    /// Whether there is something to push, and somewhere to push it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pushes: bool,
    /// Whether the settings name the branch as one pushed only when asked
    /// twice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub protected: bool,
}

/// A subagent as a list shows it; `depth` is how far below the session's own
/// agent it was started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRow {
    /// What `FromPhone::Subagent` and `FromPhone::StopAgent` call it.
    pub entry: u64,
    pub depth: usize,
    /// What it was asked.
    pub name: String,
    pub status: EntryStatus,
    /// How it stands, as the desktop words it.
    pub says: String,
    /// Whether it can be stopped by itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stops: bool,
}

/// A terminal of the session, with the last lines on its screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalRow {
    pub number: u32,
    /// What its tab says: the command that runs or ran, or the shell.
    pub name: String,
    /// Whether it runs a command, or ended one well or badly; none for a
    /// shell that has not told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<EntryStatus>,
    /// How it stands, in words.
    pub says: String,
    pub lines: String,
}
