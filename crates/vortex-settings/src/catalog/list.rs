//! Every setting of the catalog, in the order the settings page shows them.

use super::{
    Entry,
    Kind::{self, Choice, Number, Text, Theme, Toggle},
    Section::{self, Appearance, Chat, Editor, Files, Git, Layout, Terminal, Updates},
};

const fn entry(
    section: Section,
    key: &'static str,
    title: &'static str,
    description: &'static str,
    kind: Kind,
) -> Entry {
    Entry {
        key,
        title,
        description,
        kind,
        section,
    }
}

const fn color(key: &'static str, title: &'static str) -> Entry {
    entry(Chat, key, title, "As #rrggbb; empty keeps its own.", Text)
}

const FONT: Kind = Kind::Number {
    min: 6.,
    max: 72.,
    step: 1.,
};
const SIDES: &[(&str, &str)] = &[("left", "Left"), ("right", "Right")];

pub const CATALOG: &[Entry] = &[
    entry(
        Appearance,
        "theme.mode",
        "Color theme",
        "Follow the system, or always use the light or the dark theme.",
        Choice(&[("system", "System"), ("light", "Light"), ("dark", "Dark")]),
    ),
    entry(
        Appearance,
        "theme.light",
        "Light theme",
        "The theme used in light mode.",
        Theme,
    ),
    entry(
        Appearance,
        "theme.dark",
        "Dark theme",
        "The theme used in dark mode.",
        Theme,
    ),
    entry(
        Appearance,
        "ui.font_size",
        "Interface font size",
        "Every part of the interface scales with it.",
        FONT,
    ),
    entry(
        Appearance,
        "ui.font_family",
        "Interface font",
        "Empty uses the platform's font.",
        Text,
    ),
    entry(
        Editor,
        "editor.font_size",
        "Font size",
        "The size of code in the editor, diffs and tool output.",
        FONT,
    ),
    entry(
        Editor,
        "editor.font_family",
        "Font",
        "Empty uses the platform's monospace font.",
        Text,
    ),
    entry(
        Editor,
        "editor.tab_size",
        "Tab size",
        "Columns a tab takes.",
        Kind::Number {
            min: 1.,
            max: 16.,
            step: 1.,
        },
    ),
    entry(Editor, "editor.line_numbers", "Line numbers", "", Toggle),
    entry(Editor, "editor.soft_wrap", "Wrap long lines", "", Toggle),
    entry(Editor, "editor.indent_guides", "Indent guides", "", Toggle),
    entry(
        Editor,
        "editor.minimap.enabled",
        "Minimap",
        "The outline of the whole file beside the editor.",
        Toggle,
    ),
    entry(
        Editor,
        "editor.gutter.folds",
        "Folding",
        "Blocks of code fold from the gutter.",
        Toggle,
    ),
    entry(
        Editor,
        "editor.typing.auto_close_brackets",
        "Close brackets",
        "Typing an opening bracket or quote adds its closing one.",
        Toggle,
    ),
    entry(
        Editor,
        "editor.typing.auto_indent",
        "Keep indentation",
        "A new line keeps the indentation of the one before it.",
        Toggle,
    ),
    entry(
        Editor,
        "editor.show_whitespace",
        "Show whitespace",
        "Spaces and tabs are drawn as faint marks.",
        Choice(&[("none", "None"), ("all", "All")]),
    ),
    entry(
        Editor,
        "editor.markdown",
        "Open Markdown files as",
        "",
        Choice(&[("source", "Text"), ("preview", "Preview")]),
    ),
    entry(
        Editor,
        "editor.scroll_beyond_last_line",
        "Scroll past the last line",
        "",
        Choice(&[("half_page", "Half a page"), ("off", "Off")]),
    ),
    entry(
        Files,
        "files.auto_save",
        "Auto save",
        "Save an edited file once typing stops.",
        Choice(&[("off", "Off"), ("after_delay", "After a delay")]),
    ),
    entry(
        Files,
        "files.auto_save_delay",
        "Auto save delay",
        "Milliseconds without typing before the file is saved.",
        Kind::Number {
            min: 100.,
            max: 60_000.,
            step: 100.,
        },
    ),
    entry(
        Terminal,
        "terminal.font_size",
        "Font size",
        "The size of text in terminals. 0 follows the editor's.",
        Number {
            min: 0.,
            max: 72.,
            step: 1.,
        },
    ),
    entry(
        Terminal,
        "terminal.font_family",
        "Font",
        "Empty follows the editor's. A font with icons shows those that prompts draw.",
        Text,
    ),
    entry(
        Layout,
        "layout.side_panel",
        "Side panel",
        "Where the activity bar and the Files, Search and Changes panel sit.",
        Choice(SIDES),
    ),
    entry(
        Layout,
        "layout.browser",
        "Browser",
        "Where the browser panel opens, beside or under the chats.",
        Choice(&[("right", "Right"), ("left", "Left"), ("bottom", "Bottom")]),
    ),
    entry(
        Layout,
        "layout.terminal",
        "Terminal",
        "Where the terminal panel opens, beside or under the chats.",
        Choice(&[("bottom", "Bottom"), ("right", "Right"), ("left", "Left")]),
    ),
    entry(
        Layout,
        "layout.file_tree",
        "File tree",
        "Where the tree sits on the Files page.",
        Choice(SIDES),
    ),
    entry(
        Layout,
        "layout.activity_bar",
        "Activity bar",
        "Hidden, its pages stay on their commands and keys.",
        Toggle,
    ),
    entry(Layout, "layout.status_bar", "Status bar", "", Toggle),
    entry(
        Layout,
        "layout.title_bar_buttons",
        "Title bar buttons",
        "The buttons that show the side panel, the browser and the terminal; those that open under the chats sit in the status bar.",
        Toggle,
    ),
    entry(
        Chat,
        "chat.sleep_after_minutes",
        "Sleep after",
        "Minutes an idle chat's agent keeps running; it starts again with the next message. 0 keeps it running.",
        Kind::Number {
            min: 0.,
            max: 1440.,
            step: 5.,
        },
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
        "Lets messages run across the whole chat. Off keeps lines at a length that is easy to read.",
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
        "Which of the plan's limits the chat's meter shows.",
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
         extension. It asks before a site as the chat's permission mode says. Applies to \
         chats started from then on. Set for yourself only; a project cannot turn it on.",
        Toggle,
    ),
    entry(
        Chat,
        "agents.claude_subagent_model",
        "Claude Code subagent model",
        "What every subagent runs on, in chats started from then on.",
        Choice(super::SUBAGENT_MODELS),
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
        "Commit a chat's work",
        "Vortex commits for the agent: its commit tool, held to the commit rules and \
         reviewed as set, and a strip over the chat that commits the files it changed. Off, \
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
            ("session_end", "When the chat closes"),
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
