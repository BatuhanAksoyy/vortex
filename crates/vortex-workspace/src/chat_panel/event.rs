//! What a chat's tab asks of its window.

use std::path::PathBuf;

use vortex_agent::PastSession;

use crate::workspace::Destination;

#[derive(Clone, Debug, PartialEq)]
pub enum ChatPanelEvent {
    /// The tab's project name was clicked: the user wants to work in
    /// another folder.
    PickProject,
    /// The user clicked in the tab or focused it: a new chat goes beside
    /// it.
    Activated,
    /// The tab's "New session" button: another chat in the same group.
    NewTab,
    /// The tab's "Split right" button: another chat in a group beside it.
    SplitRight,
    /// Another chat in a group below it.
    SplitDown,
    /// The session is to go on in another window.
    MoveTo(Destination),
    /// The tab is to close and its conversation to be deleted.
    CloseAndDelete,
    /// The other tabs of its group are to close.
    CloseOthers,
    /// The tabs of its project are to close.
    CloseProject,
    /// The chat was drawn at another width, and with it the tabs over it.
    Resized,
    /// The tab was closed; its process ends with it.
    Removed,
    /// The tab's own close button, which shows where the dock has none: on
    /// the last tab, and while a turn runs, as closing it then is asked.
    Close,
    /// The worktree the chat worked in was merged or thrown away.
    WorktreeGone,
    /// A conversation picked on the chat's conversations page, to show in
    /// this chat, or if it is held in a worktree, in a tab of its own.
    Open {
        session: PastSession,
        worktree: Option<PathBuf>,
    },
    /// A folder picked on the projects page.
    OpenProject(PathBuf),
    /// A folder the projects page is to list no longer.
    ForgetProject(PathBuf),
    /// A folder that is not on the projects page is wanted.
    BrowseProjects,
    /// The tab's "New session in a worktree" button: another chat in the
    /// same group, on a branch and worktree of its own.
    NewWorktree,
    /// The same, asking first where it starts and what it is called.
    NewWorktreeFrom,
    /// The user answered, on the phone, the question about a site the
    /// chat's browser waits on.
    SiteAnswer(bool),
    /// What a turn changed is shown on the Git page of its project.
    ReviewTurn,
    /// The chat's own settings changed, to keep with its layout.
    SettingsChanged,
    /// The terminal under the chat was dragged to this height.
    TerminalResized(f32),
}
