use super::Translator;
use crate::Agent;

impl Translator {
    /// Whether `tool` is one of Vortex's own that needs no asking. Antigravity
    /// asks before every MCP call in its plain mode, which would put a
    /// prompt on each of Vortex's tools; the ones Vortex asks about itself
    /// (`ToolServer::asking`) still reach the user.
    pub(super) fn unasked(&self, tool: &str) -> bool {
        let Some(tools) = self
            .start
            .tools
            .as_ref()
            .filter(|_| self.start.agent == Agent::Antigravity)
        else {
            return false;
        };
        let prefix = format!("mcp__{}__", tools.name);
        tool.strip_prefix(&prefix)
            .is_some_and(|name| !tools.asking.iter().any(|asking| asking == name))
    }
}
