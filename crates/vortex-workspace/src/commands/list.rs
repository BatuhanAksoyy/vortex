//! The commands, in the order the palette lists them.

use gpui_kit::Action;
use vortex_chat::{
    GoToEnd, GoToStart, NextMessage, PageDown, PageUp, PasteAsText, PreviousMessage,
};

use super::{
    AddSelectionToMessage, CheckForUpdates, CloseEditor, CloseOtherSessions, CloseSession,
    CommandSpec, CompareActiveFile, CopyLinesDown, CopyLinesUp, DeleteLines, FindInTerminal,
    FocusEditor, FocusNextGroup, FocusPreviousGroup, GoToLine, InsertLineAbove, InsertLineBelow,
    LayoutForChat, LayoutForReview, LayoutForWeb, MoveLinesDown, MoveLinesUp,
    MoveSessionToNewWindow, NewSession, NewWindow, NewWorktreeSession, NextEditor, NextSession,
    NextWaitingSession, OpenCommitSettings, OpenDefaultKeybindings, OpenDefaultSettings,
    OpenFolder, OpenKeybindings, OpenSettings, PreviousEditor, PreviousSession, QuickOpen, Quit,
    ReopenClosedEditor, ReopenClosedSession, ResetGroupSizes, Save, SaveLayoutAs, SelectLine,
    SelectNextSame, ShowChat, ShowCommands, ShowFiles, ShowGit, ShowSearch, ShowSettings,
    ShowShortcuts, SplitEditor, SplitSessionDown, SplitSessionRight, TerminalZoomIn,
    TerminalZoomOut, TerminalZoomReset, ToggleBrowser, ToggleChanges, ToggleComment,
    ToggleSidePanel, ToggleTabMovesFocus, ToggleTerminal, ZoomIn, ZoomOut, ZoomReset,
};

pub const COMMANDS: &[CommandSpec] = &[
    spec("workbench.action.quickOpen", "Go to file", || {
        Box::new(QuickOpen)
    }),
    spec("workbench.action.showCommands", "Show all commands", || {
        Box::new(ShowCommands)
    }),
    spec("workbench.action.chat.open", "Show session", || {
        Box::new(ShowChat)
    }),
    spec("workbench.view.explorer", "Show files", || {
        Box::new(ShowFiles)
    }),
    spec("workbench.view.scm", "Show changes", || Box::new(ShowGit)),
    spec("workbench.action.findInFiles", "Search in files", || {
        Box::new(ShowSearch)
    }),
    spec(
        "workbench.action.toggleSidebarVisibility",
        "Toggle side panel",
        || Box::new(ToggleSidePanel),
    ),
    spec("simpleBrowser.show", "Toggle browser", || {
        Box::new(ToggleBrowser)
    }),
    spec(
        "workbench.action.terminal.toggleTerminal",
        "Toggle terminal",
        || Box::new(ToggleTerminal),
    ),
    spec("vortex.layout.chat", "Layout: Sessions", || {
        Box::new(LayoutForChat)
    }),
    spec("vortex.layout.review", "Layout: Review", || {
        Box::new(LayoutForReview)
    }),
    spec("vortex.layout.web", "Layout: Web", || {
        Box::new(LayoutForWeb)
    }),
    spec("vortex.layout.saveAs", "Save layout as…", || {
        Box::new(SaveLayoutAs)
    }),
    spec("git.openChange", "Show file changes", || {
        Box::new(ToggleChanges)
    }),
    spec("workbench.action.openSettings", "Open settings", || {
        Box::new(ShowSettings)
    }),
    spec("update.checkForUpdate", "Check for updates…", || {
        Box::new(CheckForUpdates)
    }),
    spec(
        "workbench.action.openSettingsJson",
        "Open user settings (JSON)",
        || Box::new(OpenSettings),
    ),
    spec("vortex.openCommitSettings", "Git: Commit settings", || {
        Box::new(OpenCommitSettings)
    }),
    spec(
        "workbench.action.openRawDefaultSettings",
        "Open default settings (JSON)",
        || Box::new(OpenDefaultSettings),
    ),
    spec(
        "workbench.action.openGlobalKeybindings",
        "Keyboard shortcuts",
        || Box::new(ShowShortcuts),
    ),
    spec(
        "workbench.action.openGlobalKeybindingsFile",
        "Open keyboard shortcuts (JSON)",
        || Box::new(OpenKeybindings),
    ),
    spec(
        "workbench.action.openDefaultKeybindingsFile",
        "Open default keyboard shortcuts (JSON)",
        || Box::new(OpenDefaultKeybindings),
    ),
    spec(
        "workbench.action.files.openFolder",
        "Open folder…",
        || Box::new(OpenFolder),
    ),
    spec("workbench.action.newWindow", "New window", || {
        Box::new(NewWindow)
    }),
    spec("workbench.action.files.save", "Save", || Box::new(Save)),
    spec("workbench.action.closeActiveEditor", "Close editor", || {
        Box::new(CloseEditor)
    }),
    spec(
        "workbench.action.reopenClosedEditor",
        "Reopen closed editor",
        || Box::new(ReopenClosedEditor),
    ),
    spec("workbench.action.splitEditor", "Split editor", || {
        Box::new(SplitEditor)
    }),
    spec(
        "workbench.action.focusFirstEditorGroup",
        "Focus editor",
        || Box::new(FocusEditor),
    ),
    spec(
        "editor.action.toggleTabFocusMode",
        "Toggle Tab key moves focus",
        || Box::new(ToggleTabMovesFocus),
    ),
    spec("workbench.action.nextEditor", "Next editor", || {
        Box::new(NextEditor)
    }),
    spec("workbench.action.previousEditor", "Previous editor", || {
        Box::new(PreviousEditor)
    }),
    spec("workbench.action.zoomIn", "Zoom in", || Box::new(ZoomIn)),
    spec("workbench.action.zoomOut", "Zoom out", || Box::new(ZoomOut)),
    spec("workbench.action.zoomReset", "Reset zoom", || {
        Box::new(ZoomReset)
    }),
    spec(
        "workbench.action.terminal.focusFind",
        "Find in terminal",
        || Box::new(FindInTerminal),
    ),
    spec(
        "workbench.action.terminal.fontZoomIn",
        "Larger text in terminals",
        || Box::new(TerminalZoomIn),
    ),
    spec(
        "workbench.action.terminal.fontZoomOut",
        "Smaller text in terminals",
        || Box::new(TerminalZoomOut),
    ),
    spec(
        "workbench.action.terminal.fontZoomReset",
        "Reset text size in terminals",
        || Box::new(TerminalZoomReset),
    ),
    spec("workbench.action.quit", "Quit", || Box::new(Quit)),
    spec("workbench.action.chat.newChat", "New session", || {
        Box::new(NewSession)
    }),
    spec(
        "vortex.newWorktreeSession",
        "New session in a worktree",
        || Box::new(NewWorktreeSession),
    ),
    spec("vortex.closeSession", "Close session", || {
        Box::new(CloseSession)
    }),
    spec("vortex.nextSession", "Next session", || {
        Box::new(NextSession)
    }),
    spec("vortex.previousSession", "Previous session", || {
        Box::new(PreviousSession)
    }),
    spec(
        "vortex.nextWaitingSession",
        "Next session waiting for you",
        || Box::new(NextWaitingSession),
    ),
    spec("vortex.closeOtherSessions", "Close other sessions", || {
        Box::new(CloseOtherSessions)
    }),
    spec(
        "vortex.reopenClosedSession",
        "Reopen closed session",
        || Box::new(ReopenClosedSession),
    ),
    spec(
        "vortex.moveSessionToNewWindow",
        "Move session to new window",
        || Box::new(MoveSessionToNewWindow),
    ),
    spec("vortex.splitSessionRight", "Split session right", || {
        Box::new(SplitSessionRight)
    }),
    spec("vortex.splitSessionDown", "Split session down", || {
        Box::new(SplitSessionDown)
    }),
    spec(
        "workbench.action.focusNextGroup",
        "Go to next session group",
        || Box::new(FocusNextGroup),
    ),
    spec(
        "workbench.action.focusPreviousGroup",
        "Go to previous session group",
        || Box::new(FocusPreviousGroup),
    ),
    spec(
        "workbench.action.evenEditorWidths",
        "Reset session group sizes",
        || Box::new(ResetGroupSizes),
    ),
    spec("vortex.chat.pageUp", "Scroll session up a page", || {
        Box::new(PageUp)
    }),
    spec("vortex.chat.pageDown", "Scroll session down a page", || {
        Box::new(PageDown)
    }),
    spec("vortex.chat.goToStart", "Go to start of session", || {
        Box::new(GoToStart)
    }),
    spec("vortex.chat.goToEnd", "Go to end of session", || {
        Box::new(GoToEnd)
    }),
    spec(
        "vortex.chat.previousMessage",
        "Go to my previous message",
        || Box::new(PreviousMessage),
    ),
    spec("vortex.chat.nextMessage", "Go to my next message", || {
        Box::new(NextMessage)
    }),
    spec(
        "vortex.chat.pasteAsText",
        "Paste into message as plain text",
        || Box::new(PasteAsText),
    ),
    spec("workbench.action.gotoLine", "Go to line…", || {
        Box::new(GoToLine)
    }),
    spec("editor.action.commentLine", "Toggle comment", || {
        Box::new(ToggleComment)
    }),
    spec("editor.action.moveLinesUpAction", "Move line up", || {
        Box::new(MoveLinesUp)
    }),
    spec(
        "editor.action.moveLinesDownAction",
        "Move line down",
        || Box::new(MoveLinesDown),
    ),
    spec("editor.action.copyLinesUpAction", "Copy line up", || {
        Box::new(CopyLinesUp)
    }),
    spec(
        "editor.action.copyLinesDownAction",
        "Copy line down",
        || Box::new(CopyLinesDown),
    ),
    spec("editor.action.deleteLines", "Delete line", || {
        Box::new(DeleteLines)
    }),
    spec(
        "editor.action.insertLineBefore",
        "Insert line above",
        || Box::new(InsertLineAbove),
    ),
    spec("editor.action.insertLineAfter", "Insert line below", || {
        Box::new(InsertLineBelow)
    }),
    spec("expandLineSelection", "Select line", || {
        Box::new(SelectLine)
    }),
    spec(
        "editor.action.addSelectionToNextFindMatch",
        "Select next occurrence",
        || Box::new(SelectNextSame),
    ),
    spec(
        "vortex.addSelectionToMessage",
        "Add selection to message",
        || Box::new(AddSelectionToMessage),
    ),
    spec(
        "workbench.files.action.compareFileWith",
        "Compare active file with…",
        || Box::new(CompareActiveFile),
    ),
];

const fn spec(
    id: &'static str,
    label: &'static str,
    build: fn() -> Box<dyn Action>,
) -> CommandSpec {
    CommandSpec { id, label, build }
}
