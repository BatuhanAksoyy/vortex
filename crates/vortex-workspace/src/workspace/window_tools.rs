//! Agents showing the user something in the window, and starting a session
//! beside their own. The keyboard stays where it is: what would take the
//! place of something the user types in is refused.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use gpui_kit::{
    AppContext as _, Context, Entity, Task, Window, base::Placement, component::dock::PanelId,
};
use vortex_bridge::{Reply, WindowCall};
use vortex_chat::agent_title;

use super::{
    Workspace,
    agent_tools::AgentTools,
    chats::Place,
    starting::{Choices, Start},
};
use crate::{
    chat_panel::{ChatPanel, Mark},
    editor_pane::{Keyboard, Request},
    new_worktree::New,
    project::Project,
    side_panel::Page,
};

const TYPING: &str = "The user is typing in the panel that would show it, so nothing was moved. \
    Name it in your message as a link instead, such as `[main.rs](src/main.rs:12)`.";
const ELSEWHERE: &str = "The user is in another session now, so nothing was moved.";
const WRITING: &str = "The user is writing a message here, so this session stays in view. Show \
    the other one on the right instead.";
const CLOSED: &str = "The window was closed.";
const STARTED: &str = "This session was started by another session's agent, and only the ones \
    the user started may start more. Tell the user what you would start.";

impl Workspace {
    pub(super) fn window_call(
        &mut self,
        from: &Entity<ChatPanel>,
        call: WindowCall,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Reply> {
        let reply = match call {
            WindowCall::OpenFile { path, line } => {
                self.open_for_agent(from, (&path, line), window, cx)
            }
            WindowCall::ShowChanges { path } => {
                return Self::show_changes_for_agent(from, path, window, cx);
            }
            WindowCall::ListSessions => Reply::text(self.list_sessions(from, cx)),
            WindowCall::ShowSession { session, beside } => {
                self.show_for_agent(from, (session, beside), window, cx)
            }
            WindowCall::StartSession { message, worktree } => {
                return self.start_for_agent(from, (message, worktree), window, cx);
            }
        };
        Task::ready(reply)
    }

    /// Whether what the agent of `project` shows is before the user.
    fn in_front(&self, project: &Entity<Project>, cx: &Context<Self>) -> bool {
        self.project(cx) == Some(project)
    }

    fn open_for_agent(
        &mut self,
        from: &Entity<ChatPanel>,
        (path, line): (&Path, Option<u32>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let project = from.read(cx).project().clone();
        let whole = whole_path(from, path, cx);
        if !whole.is_file() {
            return Reply::failed(format!("{} is not a file.", whole.display()));
        }
        let front = self.in_front(&project, cx);
        if front && project.read(cx).has_keyboard(window, cx) {
            return Reply::failed(TYPING);
        }
        let request = Request {
            keyboard: Keyboard::LeftWhereItIs,
            ..Request::at(whole, line)
        };
        project.update(cx, |project, cx| project.open_as(request, window, cx));
        if front {
            self.turn_to(Page::Files, window, cx);
        }
        shown("Open in the editor", front)
    }

    fn show_changes_for_agent(
        from: &Entity<ChatPanel>,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Reply> {
        let project = from.read(cx).project().clone();
        let root = project.read(cx).root().to_owned();
        let path = path.map(|path| {
            let whole = whole_path(from, &path, cx);
            whole.strip_prefix(&root).map_or(path, Path::to_path_buf)
        });
        let asked = path.clone();
        let read = cx.background_spawn(async move { changed(&root, asked.as_deref()) });
        cx.spawn_in(window, async move |this, cx| {
            let reply = match read.await {
                Ok(()) => this.update_in(cx, |this, window, cx| {
                    this.show_changes(&project, path, window, cx)
                }),
                Err(why) => Ok(Reply::failed(why)),
            };
            reply.unwrap_or_else(|_| Reply::failed(CLOSED))
        })
    }

    fn show_changes(
        &mut self,
        project: &Entity<Project>,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let front = self.in_front(project, cx);
        if front && project.read(cx).has_keyboard(window, cx) {
            return Reply::failed(TYPING);
        }
        if let Some(path) = path {
            let page = project.read(cx).git_page().clone();
            page.update(cx, |page, cx| page.show_file(path, cx));
        }
        if front {
            self.turn_to(Page::Git, window, cx);
        }
        shown("On the Changes page", front)
    }

    /// The sessions of `from`'s project and its worktrees.
    fn sessions_beside(
        &self,
        from: &Entity<ChatPanel>,
        cx: &Context<Self>,
    ) -> Vec<(usize, Entity<ChatPanel>)> {
        let own = checkout(from, cx);
        let tools = self.agent_tools.iter();
        let open = tools.flat_map(AgentTools::open);
        open.filter(|(_, panel)| self.holds(panel) && checkout(panel, cx) == own)
            .collect()
    }

    fn list_sessions(&self, from: &Entity<ChatPanel>, cx: &Context<Self>) -> String {
        let mut told = "The project's sessions in this window:".to_owned();
        for (number, panel) in self.sessions_beside(from, cx) {
            let shown = panel.read(cx);
            let chat = shown.chat().read(cx);
            let title = chat.title().unwrap_or("New session");
            let agent = agent_title(chat.agent_name());
            let does = match shown.mark_shown(cx) {
                Some(Mark::Waiting) => "waits for the user",
                Some(Mark::Working) => "works",
                Some(Mark::Finished) | None => "is idle",
            };
            let own = if panel == *from { " (this one)" } else { "" };
            let folder = chat.cwd().display();
            let _ = write!(
                told,
                "\n{number}. {title}{own}: {agent}, {does}, in {folder}"
            );
        }
        told
    }

    fn show_for_agent(
        &mut self,
        from: &Entity<ChatPanel>,
        (session, beside): (usize, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let mut sessions = self.sessions_beside(from, cx).into_iter();
        let Some((_, panel)) = sessions.find(|(number, _)| *number == session) else {
            return Reply::failed(format!(
                "No session {session} is open here; session_list has the ones that are."
            ));
        };
        if self.active_chat.as_ref() != Some(from) {
            return Reply::failed(ELSEWHERE);
        }
        let id = PanelId::from(panel.entity_id());
        let own = self.group_of(PanelId::from(from.entity_id()), cx);
        if self.group_of(id, cx) != own {
            self.dock
                .update(cx, |dock, cx| dock.select_panel(id, window, cx));
        } else if let Some(node) = own.filter(|_| beside && panel != *from) {
            let row = self.row_of(node, cx);
            self.split_off(&panel, (node, Placement::Right, &row), window, cx);
        } else if panel != *from {
            if from.read(cx).chat().read(cx).has_draft(cx) {
                return Reply::failed(WRITING);
            }
            self.show_chat_panel(&panel, window, cx);
        }
        Reply::text("The user sees it now.")
    }

    fn start_for_agent(
        &mut self,
        from: &Entity<ChatPanel>,
        (message, worktree): (String, Option<String>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Reply> {
        let tools = self.agent_tools.as_mut();
        // Each is asked about, except where the user lets everything run:
        // without this, one could start the next without end.
        if tools.is_some_and(|tools| tools.is_started_by_agent(from)) {
            return Task::ready(Reply::failed(STARTED));
        }
        let project = from.read(cx).project().clone();
        let Some(name) = worktree else {
            return Task::ready(self.start_beside(from, (&project, &message), window, cx));
        };
        let new = New {
            name: Some(name),
            ..New::default()
        };
        let made = self.make_worktree(project.read(cx).root().to_owned(), new, cx);
        let from = from.clone();
        cx.spawn_in(window, async move |this, cx| {
            let reply = match made.await {
                Ok(folder) => this.update_in(cx, |this, window, cx| {
                    let project = this.project_at(&folder, window, cx);
                    this.start_beside(&from, (&project, &message), window, cx)
                }),
                Err(error) => Ok(Reply::failed(format!("No worktree: {error:#}"))),
            };
            reply.unwrap_or_else(|_| Reply::failed(CLOSED))
        })
    }

    /// Starts a session in `project` as the one of `from` is set, in a tab
    /// that the user finds once they look for it.
    fn start_beside(
        &mut self,
        from: &Entity<ChatPanel>,
        (project, message): (&Entity<Project>, &str),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let own = from.read(cx).chat().read(cx);
        let start = Start {
            place: Place::Tab,
            agent: own.agent_name(),
            sign_in: Some(own.sign_in()),
            choices: Choices::of(own),
        };
        let before = self.active_chat.clone();
        let chat = self.add_chat_as(&start, project, window, cx);
        let started = self.active_chat.as_ref().zip(self.agent_tools.as_mut());
        let number = started.and_then(|(panel, tools)| {
            tools.note_started_by_agent(panel);
            tools.number_of(panel)
        });
        let number = number.unwrap_or_default();
        let sent = chat.update(cx, |chat, cx| chat.begin(message, window, cx));
        if let Some(before) = before {
            let id = PanelId::from(before.entity_id());
            self.dock
                .update(cx, |dock, cx| dock.select_panel(id, window, cx));
            self.activate(Some(before), window, cx);
        }
        let folder = project.read(cx).root().display();
        if sent {
            Reply::text(format!("Session {number} works on it, in {folder}."))
        } else {
            Reply::failed(format!(
                "Session {number} is open in {folder}, but could not start: the message waits \
                 in its box for the user to send."
            ))
        }
    }
}

/// `path` as the agent of `from` means it: from its session's folder.
fn whole_path(from: &Entity<ChatPanel>, path: &Path, cx: &Context<Workspace>) -> PathBuf {
    let folder = from.read(cx).chat().read(cx).cwd().join(path);
    vortex_sys::tidied(&folder)
}

fn shown(place: &str, front: bool) -> Reply {
    if front {
        Reply::text(format!("{place}, before the user."))
    } else {
        Reply::text(format!(
            "{place} of this project. The user is in another one and sees it when they are back."
        ))
    }
}

/// The folder of the checkout `panel`'s project is, or was made from.
fn checkout(panel: &Entity<ChatPanel>, cx: &Context<Workspace>) -> PathBuf {
    let root = panel.read(cx).project().read(cx).root();
    let main = vortex_git::main_checkout_of(root);
    let main = main.as_deref().unwrap_or(root);
    vortex_sys::canonical(main).unwrap_or_else(|_| main.to_owned())
}

/// `Err` with why there is nothing to show of `path` in the project at
/// `root`, or of all of it.
fn changed(root: &Path, path: Option<&Path>) -> Result<(), String> {
    let status = vortex_git::status(root).map_err(|error| format!("{error:#}"))?;
    let Some(path) = path else {
        let any = !status.changes.is_empty();
        return any
            .then_some(())
            .ok_or_else(|| "Nothing is changed since the last commit.".to_owned());
    };
    let changed = status.marks().contains_key(path);
    let shown = vortex_sys::slashed(path);
    changed
        .then_some(())
        .ok_or_else(|| format!("{shown} has no uncommitted changes."))
}
