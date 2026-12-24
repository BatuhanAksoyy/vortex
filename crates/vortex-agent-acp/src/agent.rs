//! The agents spoken to over ACP, and where their dialects differ.

use vortex_agent::PermissionMode;

/// An agent that speaks ACP. The protocol is shared; what it names its
/// settings and how its modes read is not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Agent {
    #[default]
    OpenCode,
    Antigravity,
}

impl Agent {
    /// The name the settings and the chat know it by.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenCode => "opencode",
            Self::Antigravity => "antigravity",
        }
    }

    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::OpenCode => "OpenCode",
            Self::Antigravity => "Antigravity",
        }
    }

    /// The config option that holds the reasoning effort.
    pub(crate) fn effort_option(self) -> &'static str {
        match self {
            Self::OpenCode => "effort",
            Self::Antigravity => "thought_level",
        }
    }

    #[must_use]
    pub fn supports_mode(self, mode: PermissionMode) -> bool {
        use PermissionMode::{AskBeforeEdits, BypassPermissions, DontAsk, Plan};
        match self {
            Self::OpenCode => matches!(mode, AskBeforeEdits | BypassPermissions | Plan),
            Self::Antigravity => mode != DontAsk,
        }
    }

    /// Where the agent's modes are not what Vortex's names promise.
    pub(crate) fn mode_words(self, mode: PermissionMode) -> Option<(&'static str, &'static str)> {
        match (self, mode) {
            (Self::OpenCode, PermissionMode::AskBeforeEdits) => Some((
                "Build",
                "Asks almost nothing, unless OpenCode's own settings say so",
            )),
            // Neither says when its plan is done, so nothing is approved.
            (_, PermissionMode::Plan) => Some((
                "Plan mode",
                "Reads and plans; choose another mode to start the work",
            )),
            _ => None,
        }
    }

    /// The value of the mode option that makes the agent behave as `mode`.
    /// Bypass is no mode of the agent's: Vortex answers each request itself
    /// (see `Translator::approval`), so the agent runs in its plain one.
    pub(crate) fn mode_value(self, mode: PermissionMode) -> &'static str {
        match (self, mode) {
            (_, PermissionMode::Plan) => "plan",
            (Self::Antigravity, PermissionMode::EditAutomatically) => "accept-edits",
            (Self::Antigravity, PermissionMode::Auto) => "auto",
            (Self::Antigravity, _) => "default",
            (Self::OpenCode, _) => "build",
        }
    }

    /// The mode the agent reports in `value`.
    pub(crate) fn mode_of(self, value: Option<&str>) -> PermissionMode {
        match (self, value) {
            (_, Some("plan")) => PermissionMode::Plan,
            (Self::Antigravity, Some("accept-edits")) => PermissionMode::EditAutomatically,
            (Self::Antigravity, Some("auto")) => PermissionMode::Auto,
            _ => PermissionMode::AskBeforeEdits,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antigravity_modes_round_trip_and_bypass_runs_in_its_plain_one() {
        let agent = Agent::Antigravity;
        for mode in [
            PermissionMode::AskBeforeEdits,
            PermissionMode::EditAutomatically,
            PermissionMode::Auto,
            PermissionMode::Plan,
        ] {
            assert_eq!(agent.mode_of(Some(agent.mode_value(mode))), mode);
        }
        assert_eq!(
            agent.mode_value(PermissionMode::BypassPermissions),
            "default"
        );
        assert!(agent.supports_mode(PermissionMode::BypassPermissions));
        assert!(!agent.supports_mode(PermissionMode::DontAsk));
    }

    #[test]
    fn opencode_knows_only_plan_and_build() {
        let agent = Agent::OpenCode;
        assert_eq!(agent.mode_value(PermissionMode::Auto), "build");
        assert_eq!(agent.mode_of(Some("plan")), PermissionMode::Plan);
        assert_eq!(agent.mode_of(Some("build")), PermissionMode::AskBeforeEdits);
        assert!(!agent.supports_mode(PermissionMode::Auto));
    }
}
