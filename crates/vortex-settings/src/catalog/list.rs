//! Every setting of the catalog, in the order the settings page shows them.

use super::{
    Entry,
    Kind::{self, Choice, Number, Text, Theme, Toggle},
    Section::{self, Appearance, Editor, Files, Layout, Terminal},
};

mod work;

/// Both lists, one after the other.
pub const CATALOG: &[Entry] = &joined::<{ LOOKS.len() + work::WORK.len() }>(LOOKS, work::WORK);

const fn joined<const N: usize>(first: &[Entry], second: &[Entry]) -> [Entry; N] {
    let mut all = [first[0]; N];
    let mut at = 1;
    while at < N {
        all[at] = if at < first.len() {
            first[at]
        } else {
            second[at - first.len()]
        };
        at += 1;
    }
    all
}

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

const FONT: Kind = Kind::Number {
    min: 6.,
    max: 72.,
    step: 1.,
};
const SIDES: &[(&str, &str)] = &[("left", "Left"), ("right", "Right")];

/// How Vortex looks and is laid out, and how its editor and terminals work.
const LOOKS: &[Entry] = &[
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
        Appearance,
        "ui.motion",
        "Motion",
        "Whether panels slide and the working mark moves. System does as the system's own setting says.",
        Choice(&[
            ("system", "System"),
            ("reduced", "Reduced"),
            ("full", "Full"),
        ]),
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
        "Where the browser panel opens, beside or under the sessions.",
        Choice(&[("right", "Right"), ("left", "Left"), ("bottom", "Bottom")]),
    ),
    entry(
        Layout,
        "layout.terminal",
        "Terminal",
        "Where the terminal panel opens, beside or under the sessions.",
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
        "The buttons that show the side panel, the browser and the terminal; those that open under the sessions sit in the status bar.",
        Toggle,
    ),
];
