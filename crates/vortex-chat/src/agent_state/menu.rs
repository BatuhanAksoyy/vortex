//! The permission modes the menu offers, and what it calls them and the
//! efforts.

use vortex_agent::{AgentBackend, Effort, PermissionMode};

/// Modes Shift+Tab goes through. The menu adds `BypassPermissions`, which
/// must be confirmed; `DontAsk` is shown when the agent reports it but never
/// offered.
pub const MENU_MODES: [PermissionMode; 4] = [
    PermissionMode::AskBeforeEdits,
    PermissionMode::EditAutomatically,
    PermissionMode::Plan,
    PermissionMode::Auto,
];

/// The name of `mode` with `backend` and what it does there.
pub fn mode_words(
    backend: &dyn AgentBackend,
    mode: PermissionMode,
) -> (&'static str, &'static str) {
    let own = backend.mode_words(mode);
    own.unwrap_or_else(|| (mode_label(mode), mode_description(mode)))
}

fn mode_label(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::AskBeforeEdits => "Ask before edits",
        PermissionMode::EditAutomatically => "Edit automatically",
        PermissionMode::Plan => "Plan mode",
        PermissionMode::Auto => "Auto mode",
        PermissionMode::DontAsk => "Don't ask",
        PermissionMode::BypassPermissions => "Bypass permissions",
    }
}

fn mode_description(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::AskBeforeEdits => "Asks before each edit and most commands",
        PermissionMode::EditAutomatically => "Edits files without asking",
        PermissionMode::Plan => "Plans first and changes nothing until you approve",
        PermissionMode::Auto => "A classifier approves most actions instead of asking",
        PermissionMode::DontAsk => "Anything not already allowed is denied",
        PermissionMode::BypassPermissions => "Runs everything without asking",
    }
}

pub fn effort_label(effort: Effort) -> &'static str {
    match effort {
        Effort::Low => "Low",
        Effort::Medium => "Medium",
        Effort::High => "High",
        Effort::Xhigh => "Extra high",
        Effort::Max => "Max",
    }
}

pub fn effort_description(effort: Effort) -> &'static str {
    match effort {
        Effort::Low => "Quick, straightforward implementation",
        Effort::Medium => "Balanced approach with standard testing",
        Effort::High => "Comprehensive implementation with extensive testing",
        Effort::Xhigh => "Extended reasoning with thorough analysis",
        Effort::Max => "Maximum capability with deepest reasoning",
    }
}

/// The mode after `mode` in the menu, for Shift+Tab.
pub fn next_mode(mode: PermissionMode) -> PermissionMode {
    let index = MENU_MODES
        .iter()
        .position(|m| *m == mode)
        .map_or(0, |i| i + 1);
    MENU_MODES[index % MENU_MODES.len()]
}
