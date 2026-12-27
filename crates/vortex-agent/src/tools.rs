/// An MCP server of Vortex's own that a session gets, started as a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolServer {
    /// What the agent calls it; its tools are named after it.
    pub name: String,
    pub command: std::path::PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Vortex commits for the agent, through its commit tool, and the
    /// agent's own `git commit` and `git push` are refused. Without it the
    /// commit tool is not offered and git is the agent's as usual.
    pub commits: bool,
    /// What the project asks of every commit message, told to the agent
    /// as it starts.
    pub commit_directives: Vec<String>,
    /// Every tool the server offers, by its own name.
    pub tools: Vec<String>,
    /// The tools that run commands on the user's machine or start another
    /// agent. The harness asks
    /// about them as it asks before a command of its own, so its permission
    /// mode and rules hold for them; the others run unasked.
    pub asking: Vec<String>,
}

impl ToolServer {
    /// What the agent is told of Vortex's tools. With [`Self::commits`],
    /// commits and pushes are Vortex's: it holds commit messages to the
    /// project's rules.
    #[must_use]
    pub fn instructions(&self) -> String {
        let name = &self.name;
        let mut told = format!(
            "This session runs in Vortex, an IDE whose tools are named mcp__{name}__*. When the \
             user asks to change how Vortex looks or works (fonts, theme, editor, layout, auto \
             save, keyboard shortcuts), use mcp__{name}__settings_get and \
             mcp__{name}__settings_set rather than editing its settings files. When they ask \
             how to do something in Vortex, look it up with mcp__{name}__vortex_help. A file \
             you name as `[main.rs](src/main.rs:12)` opens at that line when they click it. Start servers, watchers and other long-running \
             commands with mcp__{name}__terminal_run, in a terminal the user sees and can stop, \
             rather than in the background. When they ask to see a file, the changes or another \
             session, show it with mcp__{name}__open_file, mcp__{name}__show_changes or \
             mcp__{name}__session_show."
        );
        if !self.commits {
            return told;
        }
        told = format!(
            "{told} Commit with mcp__{name}__commit, never with `git commit`: Vortex holds the message \
             to the project's rules and the user may review it first. Do not push; Vortex pushes \
             as the user set it to."
        );
        if !self.commit_directives.is_empty() {
            told.push_str("\n\nThe project asks this of every commit message:");
            for directive in &self.commit_directives {
                told.push_str("\n- ");
                told.push_str(directive);
            }
        }
        told
    }
}
