//! Every user-facing command, defined once. Keybindings, the command palette
//! and menus all resolve to these actions.
//!
//! Handlers are registered at application level so a command works wherever
//! focus is, including inside dialogs that are not descendants of the
//! workspace view.

mod list;
mod text;

use gpui_kit::{Action, AnyWindowHandle, App, Context, Global, WeakEntity, Window, actions};

use vortex_chat::{
    ChatView, GoToEnd, GoToStart, NextMessage, PageDown, PageUp, PasteAsText, PreviousMessage,
};

use vortex_project::LineChange;

use crate::{editor_pane::EditorPane, workspace::Workspace};
pub use list::COMMANDS;
pub use text::{TEXT_COMMANDS, TextCommand};

actions!(
    vortex,
    [
        QuickOpen,
        ShowCommands,
        ShowChat,
        ShowFiles,
        ShowGit,
        ShowSearch,
        ToggleSidePanel,
        ToggleBrowser,
        ToggleTerminal,
        ToggleChanges,
        ShowSettings,
        ShowShortcuts,
        OpenSettings,
        CheckForUpdates,
        OpenCommitSettings,
        OpenDefaultSettings,
        OpenKeybindings,
        OpenDefaultKeybindings,
        OpenFolder,
        NewWindow,
        Save,
        CloseEditor,
        SplitEditor,
        NextEditor,
        PreviousEditor,
        ZoomIn,
        FindInTerminal,
        TerminalZoomIn,
        TerminalZoomOut,
        TerminalZoomReset,
        ZoomOut,
        ZoomReset,
        Quit,
        NewSession,
        NewWorktreeSession,
        CloseSession,
        NextSession,
        PreviousSession,
        NextWaitingSession,
        CloseOtherSessions,
        ReopenClosedSession,
        MoveSessionToNewWindow,
        SplitSessionRight,
        SplitSessionDown,
        FocusNextGroup,
        FocusPreviousGroup,
        ResetGroupSizes,
        ReopenClosedEditor,
        FocusEditor,
        ToggleTabMovesFocus,
        GoToLine,
        MoveLinesUp,
        MoveLinesDown,
        CopyLinesUp,
        CopyLinesDown,
        DeleteLines,
        InsertLineAbove,
        InsertLineBelow,
        ToggleComment,
        SelectLine,
        SelectNextSame,
        AddSelectionToMessage,
        CompareActiveFile,
        LayoutForChat,
        LayoutForReview,
        LayoutForWeb,
        SaveLayoutAs,
    ]
);

/// Goes to an open session, by its number.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = vortex, no_json)]
pub struct ShowSession(pub u64);

/// Works in a folder.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = vortex, no_json)]
pub struct OpenProject(pub std::path::PathBuf);

/// Puts files with the message being written in the active chat.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = vortex, no_json)]
pub struct AddToMessage(pub Vec<std::path::PathBuf>);

/// Opens a tab of the active session's terminal in a folder.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = vortex, no_json)]
pub struct OpenTerminalIn(pub std::path::PathBuf);

/// Arranges the panels as one of the user's own layouts, by its name.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = vortex, no_json)]
pub struct ApplyLayout(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = vortex, no_json)]
pub struct DeleteLayout(pub String);

pub struct CommandSpec {
    /// VSCode command id where an equivalent exists, so VSCode keybindings apply.
    pub id: &'static str,
    pub label: &'static str,
    build: fn() -> Box<dyn Action>,
}

impl CommandSpec {
    pub fn action(&self) -> Box<dyn Action> {
        (self.build)()
    }
}

pub fn find(id: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|spec| spec.id == id)
}

/// The workspace that application-level command handlers act on.
pub struct ActiveWorkspace {
    pub window: AnyWindowHandle,
    pub workspace: WeakEntity<Workspace>,
}

impl Global for ActiveWorkspace {}

type Handler = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

pub fn register(cx: &mut App) {
    register_for_chat(cx);
    register_for_sessions(cx);
    register_for_text(cx);
    register_for_layouts(cx);
    on::<QuickOpen>(cx, Workspace::quick_open);
    on::<ShowCommands>(cx, Workspace::show_commands);
    on::<ShowChat>(cx, Workspace::show_chat);
    on::<ShowFiles>(cx, Workspace::show_files);
    on::<ShowGit>(cx, Workspace::show_git);
    on::<FocusEditor>(cx, Workspace::focus_editor);
    on::<ToggleTabMovesFocus>(cx, Workspace::toggle_tab_moves_on);
    on::<ShowSearch>(cx, Workspace::show_search);
    on::<ToggleSidePanel>(cx, Workspace::toggle_side_panel);
    on::<ToggleBrowser>(cx, Workspace::toggle_browser);
    on::<ToggleTerminal>(cx, Workspace::toggle_terminal);
    on::<FindInTerminal>(cx, Workspace::find_in_terminal);
    on::<TerminalZoomIn>(cx, Workspace::terminal_zoom_in);
    on::<TerminalZoomOut>(cx, Workspace::terminal_zoom_out);
    on::<TerminalZoomReset>(cx, Workspace::terminal_zoom_reset);
    on::<ToggleChanges>(cx, Workspace::toggle_changes);
    on::<ShowSettings>(cx, Workspace::toggle_settings_page);
    on::<ShowShortcuts>(cx, Workspace::toggle_shortcuts_page);
    on::<OpenSettings>(cx, Workspace::open_user_settings);
    on::<CheckForUpdates>(cx, Workspace::check_for_updates);
    on::<OpenCommitSettings>(cx, Workspace::open_commit_settings);
    on::<OpenDefaultSettings>(cx, Workspace::open_default_settings);
    on::<OpenKeybindings>(cx, Workspace::open_user_keybindings);
    on::<OpenDefaultKeybindings>(cx, Workspace::open_default_keybindings);
    on::<OpenFolder>(cx, Workspace::prompt_open_folder);
    on::<Save>(cx, Workspace::save);
    on::<CloseEditor>(cx, Workspace::close_editor);
    on::<SplitEditor>(cx, Workspace::split_editor);
    on::<NextEditor>(cx, Workspace::next_editor);
    on::<PreviousEditor>(cx, Workspace::previous_editor);
    on::<ZoomIn>(cx, Workspace::zoom_in);
    on::<ZoomOut>(cx, Workspace::zoom_out);
    on::<ZoomReset>(cx, Workspace::zoom_reset);
    on::<ReopenClosedEditor>(cx, Workspace::reopen_closed_editor);
    cx.on_action(|_: &NewWindow, cx: &mut App| crate::windows::open_another(cx));
    cx.on_action(|_: &Quit, cx: &mut App| {
        // Deferred as in `with_workspace`; without a window nothing is open
        // that could be lost.
        cx.defer(move |cx| {
            let active = cx.try_global::<ActiveWorkspace>();
            let window = crate::windows::to_ask_in(active.map(|active| active.window), cx);
            let asked = window.map(|window| {
                window.update(cx, |_, window, cx| crate::workspace::quit(window, cx))
            });
            if !matches!(asked, Some(Ok(()))) {
                cx.quit();
            }
        });
    });
}

fn register_for_sessions(cx: &mut App) {
    on::<NewSession>(cx, Workspace::new_session);
    on::<NewWorktreeSession>(cx, Workspace::new_worktree_session);
    on::<CloseSession>(cx, Workspace::close_session);
    on::<NextSession>(cx, Workspace::next_session);
    on::<PreviousSession>(cx, Workspace::previous_session);
    on::<NextWaitingSession>(cx, Workspace::next_waiting_session);
    on::<CloseOtherSessions>(cx, Workspace::close_other_sessions);
    on::<ReopenClosedSession>(cx, Workspace::reopen_closed_session);
    on::<MoveSessionToNewWindow>(cx, Workspace::move_to_new_window);
    on::<SplitSessionRight>(cx, Workspace::split_session_right);
    on::<SplitSessionDown>(cx, Workspace::split_session_down);
    on::<FocusNextGroup>(cx, Workspace::next_group);
    on::<FocusPreviousGroup>(cx, Workspace::previous_group);
    on::<ResetGroupSizes>(cx, Workspace::even_groups);
    cx.on_action(|action: &ShowSession, cx: &mut App| {
        let id = action.0;
        with_workspace(cx, move |workspace, window, cx| {
            workspace.show_session(id, window, cx);
        });
    });
    cx.on_action(|action: &OpenProject, cx: &mut App| {
        let folder = action.0.clone();
        with_workspace(cx, move |workspace, window, cx| {
            workspace.open_folder(&folder, window, cx);
        });
    });
}

fn register_for_layouts(cx: &mut App) {
    on::<LayoutForChat>(cx, Workspace::layout_for_chat);
    on::<LayoutForReview>(cx, Workspace::layout_for_review);
    on::<LayoutForWeb>(cx, Workspace::layout_for_web);
    on::<SaveLayoutAs>(cx, Workspace::save_layout_as);
    cx.on_action(|action: &ApplyLayout, cx: &mut App| {
        let name = action.0.clone();
        with_workspace(cx, move |workspace, window, cx| {
            workspace.apply_layout(&name, window, cx);
        });
    });
    cx.on_action(|action: &DeleteLayout, cx: &mut App| {
        let name = action.0.clone();
        with_workspace(cx, move |workspace, window, cx| {
            workspace.delete_layout(&name, window, cx);
        });
    });
}

/// What the editor does to the text it shows.
fn register_for_text(cx: &mut App) {
    on::<GoToLine>(cx, Workspace::go_to_line);
    on::<MoveLinesUp>(cx, |workspace, window, cx| {
        workspace.change_lines(LineChange::MoveUp, window, cx);
    });
    on::<MoveLinesDown>(cx, |workspace, window, cx| {
        workspace.change_lines(LineChange::MoveDown, window, cx);
    });
    on::<CopyLinesUp>(cx, |workspace, window, cx| {
        workspace.change_lines(LineChange::CopyUp, window, cx);
    });
    on::<CopyLinesDown>(cx, |workspace, window, cx| {
        workspace.change_lines(LineChange::CopyDown, window, cx);
    });
    on::<DeleteLines>(cx, |workspace, window, cx| {
        workspace.change_lines(LineChange::Delete, window, cx);
    });
    on::<InsertLineAbove>(cx, |workspace, window, cx| {
        workspace.change_lines(LineChange::InsertAbove, window, cx);
    });
    on::<InsertLineBelow>(cx, |workspace, window, cx| {
        workspace.change_lines(LineChange::InsertBelow, window, cx);
    });
    on::<ToggleComment>(cx, |workspace, window, cx| {
        workspace.with_editor(window, cx, EditorPane::toggle_comment);
    });
    on::<SelectLine>(cx, |workspace, window, cx| {
        workspace.with_editor(window, cx, EditorPane::select_line);
    });
    on::<SelectNextSame>(cx, |workspace, window, cx| {
        workspace.with_editor(window, cx, EditorPane::select_next_same);
    });
    on::<AddSelectionToMessage>(cx, Workspace::add_selection_to_message);
    on::<CompareActiveFile>(cx, Workspace::compare_active_file);
    cx.on_action(|action: &AddToMessage, cx: &mut App| {
        let paths = action.0.clone();
        with_workspace(cx, move |workspace, window, cx| {
            workspace.add_to_message(paths, window, cx);
        });
    });
    cx.on_action(|action: &OpenTerminalIn, cx: &mut App| {
        let folder = action.0.clone();
        with_workspace(cx, move |workspace, window, cx| {
            workspace.open_terminal_in(&folder, window, cx);
        });
    });
}

/// What a chat does itself while it has the keyboard, for the command
/// palette: there it is the active one's to do.
fn register_for_chat(cx: &mut App) {
    on::<PageUp>(cx, |workspace, _, cx| {
        workspace.in_chat(cx, ChatView::page_up);
    });
    on::<PageDown>(cx, |workspace, _, cx| {
        workspace.in_chat(cx, ChatView::page_down);
    });
    on::<GoToStart>(cx, |workspace, _, cx| {
        workspace.in_chat(cx, ChatView::go_to_start);
    });
    on::<GoToEnd>(cx, |workspace, _, cx| {
        workspace.in_chat(cx, ChatView::go_to_end);
    });
    on::<PreviousMessage>(cx, |workspace, _, cx| {
        workspace.in_chat(cx, ChatView::previous_message);
    });
    on::<NextMessage>(cx, |workspace, _, cx| {
        workspace.in_chat(cx, ChatView::next_message);
    });
    on::<PasteAsText>(cx, |workspace, window, cx| {
        workspace.in_chat(cx, |chat, cx| chat.paste_as_text(window, cx));
    });
}

fn on<A: Action>(cx: &mut App, handler: Handler) {
    cx.on_action(move |_: &A, cx: &mut App| with_workspace(cx, handler));
}

/// Deferred so the handler runs after the dispatching window is released.
fn with_workspace(
    cx: &mut App,
    handler: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) {
    let Some(active) = cx.try_global::<ActiveWorkspace>() else {
        return;
    };
    let (window, workspace) = (active.window, active.workspace.clone());
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, cx| {
            workspace.update(cx, |workspace, cx| workspace.command(handler, window, cx))
        });
    });
}

#[cfg(test)]
mod tests {
    use super::COMMANDS;
    use std::collections::HashSet;

    #[test]
    fn command_ids_and_labels_are_unique() {
        let ids: HashSet<_> = COMMANDS.iter().map(|c| c.id).collect();
        let labels: HashSet<_> = COMMANDS.iter().map(|c| c.label).collect();
        assert_eq!(ids.len(), COMMANDS.len());
        assert_eq!(labels.len(), COMMANDS.len());
    }

    /// Names that are written with a capital wherever they stand.
    const NAMES: [&str; 2] = ["(JSON)", "Tab"];

    #[test]
    fn labels_are_in_sentence_case_and_speak_of_sessions() {
        for command in COMMANDS {
            let label = command.label;
            // "Git: Commit settings": what follows a colon starts anew.
            for part in label.split(": ") {
                let rest = part.split(' ').skip(1);
                let capital = |word: &&str| word.starts_with(char::is_uppercase);
                let mut wrong = rest.filter(capital).filter(|word| !NAMES.contains(word));
                assert_eq!(wrong.next(), None, "{label}");
            }
            let lower = label.to_lowercase();
            let other = ["chat", "conversation"]
                .iter()
                .find(|it| lower.contains(*it));
            assert_eq!(other, None, "{label}");
        }
    }

    #[test]
    fn every_default_keybinding_targets_a_known_command() {
        let keymap = vortex_keymap::resolve(None, vortex_keymap::Platform::Linux).unwrap();
        for binding in keymap.bindings {
            assert!(
                super::find(&binding.command).is_some(),
                "{}",
                binding.command
            );
        }
    }
}
