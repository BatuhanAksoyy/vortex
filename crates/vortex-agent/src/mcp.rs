//! The MCP servers a session was given, and how each stands.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpServer {
    pub name: String,
    pub status: McpStatus,
    /// Why it did not start.
    pub error: Option<String>,
    /// Where it was set up, as the agent calls it; empty until it says.
    pub scope: String,
    /// The tools it offers, once it is connected and the agent lists them.
    pub tools: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum McpStatus {
    Connected,
    /// Still starting.
    #[default]
    Pending,
    /// Waits for the user to sign in to it.
    NeedsSignIn,
    Failed,
    /// Turned off by the user.
    Off,
}

impl McpStatus {
    /// Its tools are missing though the user wants them.
    #[must_use]
    pub fn is_trouble(self) -> bool {
        matches!(self, Self::NeedsSignIn | Self::Failed)
    }
}

/// What the user does about a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpChange {
    /// Stays on or off in the project from here on.
    Turn(bool),
    /// Tries it once more.
    Reconnect,
}
