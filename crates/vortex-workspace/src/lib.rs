//! The Vortex window: layout, the session list, chat tabs, editor tabs, pickers, and the
//! commands that drive them.

mod appearance;
mod bar_commands;
mod browser;
mod chat_news;
mod chat_panel;
mod cli_version;
mod commands;
mod commit_review;
mod commit_settings;
mod config;
mod conversation_picker;
mod deleting;
mod editor_pane;
mod ended_worktrees;
mod file_icon;
mod files_page;
mod git_page;
mod harness_mark;
mod kept_file;
mod kept_windows;
mod keys;
mod menu_label;
mod menus;
mod missing_session;
mod name_prompt;
mod new_worktree;
mod one_side;
mod panel_layouts;
mod pickers;
mod programs;
mod project;
mod project_accounts;
mod project_picker;
mod pushing;
mod recent_projects;
mod remote;
mod remote_dialog;
mod repo_status;
mod row_tip;
mod saved_layout;
mod search_page;
mod session_archive;
mod session_list;
mod session_names;
mod settings_page;
mod shortcuts_page;
mod side_panel;
mod still;
mod tab_strip;
mod tab_width;
mod terminal;
mod updates;
mod whats_new;
mod windows;
mod workspace;

use gpui_kit::App;

pub use cli_version::{CliVersion, CliVersionEvent};
pub use remote::{Hub as RemoteHub, hub as remote_hub};
pub use updates::{watch as watch_updates, watch_with as watch_updates_with};
pub use vortex_chat::Assets;
pub use whats_new::{announce as announce_whats_new, show as show_whats_new};
pub use windows::{hear_starts, open_first as open_first_window};
pub use workspace::Workspace;

/// Registers themes, configuration state and application-level commands.
/// Call once, after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    appearance::register_themes(cx);
    // Before the configuration, which keeps the bindings it finds.
    browser::bind_keys(cx);
    terminal::bind_keys(cx);
    menus::init(cx);
    config::init(cx);
    programs::init(cx);
    remote::init(cx);
    commands::register(cx);
}
