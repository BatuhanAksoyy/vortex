//! The harnesses' CLI programs, which every window's chats and status bar
//! share, run from where the settings say or else found where they are.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

use gpui_kit::{App, BorrowAppContext as _, Global};
use vortex_agent::Program;
use vortex_settings::AgentSettings;

/// Under the home folder, where the CLIs' installers put them: Claude
/// Code's native installer, its older one that left only a shell alias,
/// and npm or Bun set to install into the home folder.
const CLAUDE_KNOWN: &[&str] = &[
    ".local/bin/claude",
    ".claude/local/claude",
    ".npm-global/bin/claude",
    ".bun/bin/claude",
];
const CODEX_KNOWN: &[&str] = &[
    ".local/bin/codex",
    ".npm-global/bin/codex",
    ".bun/bin/codex",
];

const OPENCODE_KNOWN: &[&str] = &[
    ".opencode/bin/opencode",
    ".local/bin/opencode",
    ".npm-global/bin/opencode",
    ".bun/bin/opencode",
];

const ANTIGRAVITY_KNOWN: &[&str] = &[".local/bin/agy"];

#[derive(Clone)]
pub struct Programs {
    pub claude: Program,
    pub codex: Program,
    pub opencode: Program,
    pub antigravity: Program,
    /// Whether Claude Code starts with Claude in Chrome.
    pub claude_in_chrome: Rc<Cell<bool>>,
    /// The model Claude Code's subagents run on; empty for its own choice.
    pub claude_subagent_model: Rc<RefCell<String>>,
}

impl Global for Programs {}

impl Default for Programs {
    fn default() -> Self {
        Self {
            claude: Program::new("claude", CLAUDE_KNOWN),
            codex: Program::new("codex", CODEX_KNOWN),
            opencode: Program::new("opencode", OPENCODE_KNOWN),
            antigravity: Program::new("agy", ANTIGRAVITY_KNOWN),
            claude_in_chrome: Rc::default(),
            claude_subagent_model: Rc::default(),
        }
    }
}

pub fn init(cx: &mut App) {
    cx.set_global(Programs::default());
}

pub fn programs(cx: &App) -> Programs {
    cx.try_global::<Programs>().cloned().unwrap_or_default()
}

/// Runs the programs `agents` gives from now on. Whatever watches
/// [`Programs`] hears of a change, so a CLI found there shows at once.
pub fn apply(agents: &AgentSettings, cx: &mut App) {
    let Some(programs) = cx.try_global::<Programs>().cloned() else {
        return;
    };
    programs.claude_in_chrome.set(agents.claude_in_chrome);
    programs
        .claude_subagent_model
        .replace(agents.claude_subagent_model.clone());
    let claude = programs.claude.choose(chosen(&agents.claude_path));
    let codex = programs.codex.choose(chosen(&agents.codex_path));
    let opencode = programs.opencode.choose(chosen(&agents.opencode_path));
    let antigravity = programs
        .antigravity
        .choose(chosen(&agents.antigravity_path));
    if claude || codex || opencode || antigravity {
        cx.update_global::<Programs, _>(|_, _| {});
    }
}

/// `path` with `~/` as the home folder; `None` when it is empty.
pub(crate) fn chosen(path: &str) -> Option<PathBuf> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    let home = std::env::home_dir();
    Some(match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(path),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_path_looks_and_a_home_path_is_expanded() {
        assert_eq!(chosen("  "), None);
        assert_eq!(chosen("/opt/claude"), Some(PathBuf::from("/opt/claude")));
        let home = std::env::home_dir().unwrap();
        assert_eq!(chosen("~/bin/claude"), Some(home.join("bin/claude")));
    }
}
