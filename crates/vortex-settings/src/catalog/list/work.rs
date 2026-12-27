//! The settings of the work itself: the chats and their agents, Git and
//! updates.

use super::super::{
    Entry,
    Kind::{self, Choice, Text, Toggle},
    SUBAGENT_MODELS,
    Section::{Chat, Git, Updates},
};
use super::entry;

const NOTIFY: &[(&str, &str)] = &[
    ("never", "Never"),
    ("in_background", "In the background"),
    ("always", "Always"),
];

const fn color(key: &'static str, title: &'static str) -> Entry {
    entry(Chat, key, title, "As #rrggbb; empty keeps its own.", Text)
}

pub(super) const WORK: &[Entry] = &[
    entry(
        Chat,
        "chat.sleep_after_minutes",
        "Sleep after",
        "Minutes an idle session's agent keeps running; it starts again with the next message. 0 keeps it running.",
        Kind::Number {
            min: 0.,
            max: 1440.,
            step: 5.,
        },
    ),
    entry(
        Chat,
        "chat.enter_sends",
        "Enter sends the message",
        "Shift+Enter breaks the line. Off, Enter breaks the line and Ctrl+Enter, or Cmd+Enter on macOS, sends.",
        Toggle,
    ),
    entry(
        Chat,
        "chat.notify_waiting",
        "Notify when an agent waits for you",
        "The system's notification, which leads to the session.",
        Choice(NOTIFY),
    ),
    entry(
        Chat,
        "chat.notify_finished",
        "Notify when an agent finishes",
        "The system's notification, which leads to the session.",
        Choice(NOTIFY),
    ),
    entry(
        Chat,
        "chat.longest_paste_lines",
        "Longest paste in the message box",
        "A paste of more lines than this becomes a card, which opens to read or edit. 0 keeps every paste in the box.",
        Kind::Number {
            min: 0.,
            max: 10_000.,
            step: 10.,
        },
    ),
    entry(
        Chat,
        "chat.full_width",
        "Full width",
        "Lets messages run across the whole width. Off keeps lines at a length that is easy to read.",
        Toggle,
    ),
    entry(
        Chat,
        "chat.group_lookups",
        "Group what the agent looks up",
        "Shows files read and searches made one after another as one line, which opens to each.",
        Toggle,
    ),
    entry(
        Chat,
        "chat.usage_meter",
        "Usage meter",
        "Which of the plan's limits the session's meter shows.",
        Choice(&[
            ("fuller", "Nearest limit"),
            ("session", "5-hour limit"),
            ("weekly", "Weekly limit"),
            ("both", "Both"),
        ]),
    ),
    color("chat.colors.claude", "Claude Code color"),
    color("chat.colors.codex", "Codex color"),
    color("chat.colors.opencode", "OpenCode color"),
    color("chat.colors.antigravity", "Antigravity color"),
    entry(
        Chat,
        "agents.ask_before_browsing",
        "Ask before browsing a site",
        "The agent's browser asks before it uses a site off this machine. \
         Set for yourself only; a project cannot turn it off.",
        Toggle,
    ),
    entry(
        Chat,
        "agents.claude_in_chrome",
        "Claude in Chrome",
        "Claude Code can use your own Chrome, with your sign-ins, through the Claude in Chrome \
         extension. It asks before a site as the session's permission mode says. Applies to \
         sessions started from then on. Set for yourself only; a project cannot turn it on.",
        Toggle,
    ),
    entry(
        Chat,
        "agents.claude_subagent_model",
        "Claude Code subagent model",
        "What every subagent runs on, in sessions started from then on.",
        Choice(SUBAGENT_MODELS),
    ),
    entry(
        Chat,
        "agents.claude_path",
        "Claude Code program",
        "The claude program to run, as a path. Empty looks on PATH and where \
         its installers put it.",
        Text,
    ),
    entry(
        Chat,
        "agents.codex_path",
        "Codex program",
        "The codex program to run, as a path. Empty looks on PATH and where \
         its installers put it.",
        Text,
    ),
    entry(
        Chat,
        "agents.opencode_path",
        "OpenCode program",
        "The opencode program to run, as a path. Empty looks on PATH and where \
         its installers put it.",
        Text,
    ),
    entry(
        Chat,
        "agents.antigravity_path",
        "Antigravity program",
        "The agy program to run, as a path. Empty looks on PATH and where \
         its installer puts it.",
        Text,
    ),
    entry(
        Git,
        "git.commit.enabled",
        "Commit a session's work",
        "Vortex commits for the agent: its commit tool, held to the commit rules and \
         reviewed as set, and a strip over the session that commits the files it changed. Off, \
         the agent uses git itself.",
        Toggle,
    ),
    entry(
        Git,
        "git.commit.review",
        "Review each commit",
        "A commit waits for you to approve or edit its message.",
        Toggle,
    ),
    entry(
        Git,
        "git.push.policy",
        "Push",
        "When Vortex pushes a branch.",
        Choice(&[
            ("never", "Never"),
            ("manual", "With the Push button"),
            ("after_commit", "After each commit"),
            ("session_end", "When the session closes"),
        ]),
    ),
    entry(
        Git,
        "git.auto_fetch",
        "Fetch by itself",
        "Read the remote every few minutes while the Git page is open, so it knows \
         what waits to be pulled.",
        Toggle,
    ),
    entry(
        Git,
        "git.worktrees",
        "Where worktrees are kept",
        "The folder new sessions' worktrees are made in. Those that are there stay.",
        Choice(&[
            ("vortex", "With Vortex's data"),
            ("beside_project", "Beside the project"),
        ]),
    ),
    entry(
        Updates,
        "update.check",
        "Check for updates",
        "Look for a newer Vortex on GitHub at start and every few hours.",
        Toggle,
    ),
];
