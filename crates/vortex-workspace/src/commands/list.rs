//! The commands, in the order the palette lists them.

use gpui_kit::Action;
use vortex_chat::{
    GoToEnd, GoToStart, NextMessage, PageDown, PageUp, PasteAsText, PreviousMessage,
};

use super::{
    CheckForUpdates, CloseEditor, CloseOtherSessions, CloseSession, CommandSpec, FocusEditor,
    FocusNextGroup, FocusPreviousGroup, MoveSessionToNewWindow, NewSession, NewWindow,
    NewWorktreeSession, NextEditor, NextSession, NextWaitingSession, OpenCommitSettings,
    OpenDefaultKeybindings, OpenDefaultSettings, OpenFolder, OpenKeybindings, OpenSettings,
    PreviousEditor, PreviousSession, QuickOpen, Quit, ReopenClosedEditor, ReopenClosedSession,
    ResetGroupSizes, Save, ShowChat, ShowCommands, ShowFiles, ShowGit, ShowSearch, ShowSettings,
    ShowShortcuts, SplitEditor, SplitSessionDown, SplitSessionRight, ToggleBrowser, ToggleChanges,
    ToggleSidePanel, ToggleTabMovesFocus, ToggleTerminal, ZoomIn, ZoomOut, ZoomReset,
};

pub const COMMANDS: &[CommandSpec] = &[
    spec("workbench.action.quickOpen", "Go to File", || {
        Box::new(QuickOpen)
    }),
    spec("workbench.action.showCommands", "Show All Commands", || {
        Box::new(ShowCommands)
    }),
    spec("workbench.action.chat.open", "Show Chat", || {
        Box::new(ShowChat)
    }),
    spec("workbench.view.explorer", "Show Files", || {
        Box::new(ShowFiles)
    }),
    spec("workbench.view.scm", "Show Changes", || Box::new(ShowGit)),
    spec("workbench.action.findInFiles", "Search in Files", || {
        Box::new(ShowSearch)
    }),
    spec(
        "workbench.action.toggleSidebarVisibility",
        "Toggle Side Panel",
        || Box::new(ToggleSidePanel),
    ),
    spec("simpleBrowser.show", "Toggle Browser", || {
        Box::new(ToggleBrowser)
    }),
    spec(
        "workbench.action.terminal.toggleTerminal",
        "Toggle Terminal",
        || Box::new(ToggleTerminal),
    ),
    spec("git.openChange", "Show File Changes", || {
        Box::new(ToggleChanges)
    }),
    spec("workbench.action.openSettings", "Open Settings", || {
        Box::new(ShowSettings)
    }),
    spec("update.checkForUpdate", "Check for Updates…", || {
        Box::new(CheckForUpdates)
    }),
    spec(
        "workbench.action.openSettingsJson",
        "Open User Settings (JSON)",
        || Box::new(OpenSettings),
    ),
    spec("vortex.openCommitSettings", "Git: Commit Settings", || {
        Box::new(OpenCommitSettings)
    }),
    spec(
        "workbench.action.openRawDefaultSettings",
        "Open Default Settings (JSON)",
        || Box::new(OpenDefaultSettings),
    ),
    spec(
        "workbench.action.openGlobalKeybindings",
        "Keyboard Shortcuts",
        || Box::new(ShowShortcuts),
    ),
    spec(
        "workbench.action.openGlobalKeybindingsFile",
        "Open Keyboard Shortcuts (JSON)",
        || Box::new(OpenKeybindings),
    ),
    spec(
        "workbench.action.openDefaultKeybindingsFile",
        "Open Default Keyboard Shortcuts (JSON)",
        || Box::new(OpenDefaultKeybindings),
    ),
    spec(
        "workbench.action.files.openFolder",
        "Open Folder…",
        || Box::new(OpenFolder),
    ),
    spec("workbench.action.newWindow", "New Window", || {
        Box::new(NewWindow)
    }),
    spec("workbench.action.files.save", "Save", || Box::new(Save)),
    spec("workbench.action.closeActiveEditor", "Close Editor", || {
        Box::new(CloseEditor)
    }),
    spec(
        "workbench.action.reopenClosedEditor",
        "Reopen Closed Editor",
        || Box::new(ReopenClosedEditor),
    ),
    spec("workbench.action.splitEditor", "Split Editor", || {
        Box::new(SplitEditor)
    }),
    spec(
        "workbench.action.focusFirstEditorGroup",
        "Focus Editor",
        || Box::new(FocusEditor),
    ),
    spec(
        "editor.action.toggleTabFocusMode",
        "Toggle Tab Key Moves Focus",
        || Box::new(ToggleTabMovesFocus),
    ),
    spec("workbench.action.nextEditor", "Next Editor", || {
        Box::new(NextEditor)
    }),
    spec("workbench.action.previousEditor", "Previous Editor", || {
        Box::new(PreviousEditor)
    }),
    spec("workbench.action.zoomIn", "Zoom In", || Box::new(ZoomIn)),
    spec("workbench.action.zoomOut", "Zoom Out", || Box::new(ZoomOut)),
    spec("workbench.action.zoomReset", "Reset Zoom", || {
        Box::new(ZoomReset)
    }),
    spec("workbench.action.quit", "Quit", || Box::new(Quit)),
    spec("workbench.action.chat.newChat", "New Session", || {
        Box::new(NewSession)
    }),
    spec(
        "vortex.newWorktreeSession",
        "New Session in a Worktree",
        || Box::new(NewWorktreeSession),
    ),
    spec("vortex.closeSession", "Close Session", || {
        Box::new(CloseSession)
    }),
    spec("vortex.nextSession", "Next Session", || {
        Box::new(NextSession)
    }),
    spec("vortex.previousSession", "Previous Session", || {
        Box::new(PreviousSession)
    }),
    spec(
        "vortex.nextWaitingSession",
        "Next Session Waiting for You",
        || Box::new(NextWaitingSession),
    ),
    spec("vortex.closeOtherSessions", "Close Other Sessions", || {
        Box::new(CloseOtherSessions)
    }),
    spec(
        "vortex.reopenClosedSession",
        "Reopen Closed Session",
        || Box::new(ReopenClosedSession),
    ),
    spec(
        "vortex.moveSessionToNewWindow",
        "Move Session to New Window",
        || Box::new(MoveSessionToNewWindow),
    ),
    spec("vortex.splitSessionRight", "Split Session Right", || {
        Box::new(SplitSessionRight)
    }),
    spec("vortex.splitSessionDown", "Split Session Down", || {
        Box::new(SplitSessionDown)
    }),
    spec(
        "workbench.action.focusNextGroup",
        "Go to Next Session Group",
        || Box::new(FocusNextGroup),
    ),
    spec(
        "workbench.action.focusPreviousGroup",
        "Go to Previous Session Group",
        || Box::new(FocusPreviousGroup),
    ),
    spec(
        "workbench.action.evenEditorWidths",
        "Reset Session Group Sizes",
        || Box::new(ResetGroupSizes),
    ),
    spec("vortex.chat.pageUp", "Scroll Chat Up a Page", || {
        Box::new(PageUp)
    }),
    spec("vortex.chat.pageDown", "Scroll Chat Down a Page", || {
        Box::new(PageDown)
    }),
    spec("vortex.chat.goToStart", "Go to Start of Chat", || {
        Box::new(GoToStart)
    }),
    spec("vortex.chat.goToEnd", "Go to End of Chat", || {
        Box::new(GoToEnd)
    }),
    spec(
        "vortex.chat.previousMessage",
        "Go to My Previous Message",
        || Box::new(PreviousMessage),
    ),
    spec("vortex.chat.nextMessage", "Go to My Next Message", || {
        Box::new(NextMessage)
    }),
    spec(
        "vortex.chat.pasteAsText",
        "Paste into Message as Plain Text",
        || Box::new(PasteAsText),
    ),
];

const fn spec(
    id: &'static str,
    label: &'static str,
    build: fn() -> Box<dyn Action>,
) -> CommandSpec {
    CommandSpec { id, label, build }
}
