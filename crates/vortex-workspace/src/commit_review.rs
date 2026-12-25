//! A commit an agent asks for with Vortex's `commit` tool, over its chat until
//! the user commits or rejects it. The files it takes are listed, and the
//! message can be edited first; it is held to the settings' rules again on
//! the way out.

mod phone;
mod view;

use std::path::{Path, PathBuf};

use async_channel::Sender;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, SharedString, Subscription,
    Task, Window,
    component::input::{InputEvent, InputState, TextareaState},
};
pub(crate) use phone::COMMIT_REQUEST;
use vortex_bridge::Reply;
use vortex_git::{MessageRules, Status};
use vortex_settings::{CommitSettings, PushSettings};

use crate::{chat_panel::Uncommitted, project::Project};

const MESSAGE_ROWS: (usize, usize) = (3, 10);

/// The rules from the settings.
///
/// # Errors
/// When one of the settings' patterns is not a valid regular expression.
pub(crate) fn message_rules(commit: &CommitSettings) -> Result<MessageRules, String> {
    MessageRules::new(&commit.strip, commit.subject_max, commit.conventional)
        .map_err(|error| format!("git.commit.strip: {error}"))?
        .with_checks(&commit.require, &commit.forbid)
        .map_err(|error| format!("git.commit.require or forbid: {error}"))
}

/// `message` cleaned, or what keeps it from being committed.
pub(crate) fn checked(message: &str, rules: &MessageRules) -> Result<String, String> {
    let message = rules.clean(message);
    let problems = rules.problems(&message);
    if problems.is_empty() {
        Ok(message)
    } else {
        Err(problems.join(" "))
    }
}

/// A file the commit takes, with its lines added and removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct File {
    pub path: String,
    /// Where it was renamed from.
    pub original: Option<String>,
    pub letter: char,
    pub added: usize,
    pub removed: usize,
    /// The other session that changed it, and not this one.
    pub session: Option<SharedString>,
    /// Whether the commit takes it.
    pub taken: bool,
}

/// The changes in `status` under `targets`, paths from the repository's
/// top that may be folders; every change when there are none.
pub(crate) fn files(status: &Status, targets: &[PathBuf]) -> Vec<File> {
    let wanted = |path: &Path| targets.is_empty() || targets.iter().any(|t| path.starts_with(t));
    let mut files: Vec<File> = Vec::new();
    for change in &status.changes {
        let original = change.original.as_deref();
        if !wanted(&change.path) && !original.is_some_and(wanted) {
            continue;
        }
        let path = vortex_sys::slashed(&change.path);
        let counts = status.counts(change);
        let (added, removed) = counts.map_or((0, 0), |c| (c.added, c.removed));
        match files.iter_mut().find(|file| file.path == path) {
            // Staged and changed again since: one file, all its lines.
            Some(file) => {
                file.added += added;
                file.removed += removed;
            }
            None => files.push(File {
                path,
                original: original.map(vortex_sys::slashed),
                letter: change.kind.letter(),
                added,
                removed,
                session: None,
                taken: true,
            }),
        }
    }
    files
}

/// Commits `files` in `project`, which the agent asked for by `paths`: as it
/// asked while all are taken, else only those that are. Returns the
/// commit's id.
pub(crate) fn commit_taken(
    project: &Path,
    message: &str,
    paths: &[String],
    files: &[File],
) -> anyhow::Result<String> {
    if files.iter().all(|file| file.taken) {
        return vortex_git::commit_paths(project, message, paths);
    }
    let taken = files.iter().filter(|file| file.taken);
    let taken = taken.flat_map(|file| std::iter::once(&file.path).chain(&file.original));
    let taken: Vec<String> = taken.cloned().collect();
    // Named from the repository's top, which `project` may lie below.
    let top = vortex_git::top_folder(project)?;
    vortex_git::commit_paths(&top, message, &taken)
}

pub enum CommitReviewEvent {
    Closed { committed: bool },
}

pub struct CommitReview {
    project: PathBuf,
    paths: Vec<String>,
    files: Vec<File>,
    branch: Option<String>,
    /// What the agent sent, to tell it when the commit says otherwise.
    asked: String,
    rules: MessageRules,
    push: Option<PushSettings>,
    /// The project, whose editors may hold what is not saved.
    editing: Option<Entity<Project>>,
    message: Entity<TextareaState>,
    /// The message as it was offered.
    offered: String,
    /// What the agent is told when the user rejects it.
    note: Entity<InputState>,
    reply: Sender<Reply>,
    error: Option<SharedString>,
    /// How many times it was refused, by the rules or by git.
    tries: u32,
    committing: Option<Task<()>>,
    focus: FocusHandle,
    _typed: Subscription,
}

impl EventEmitter<CommitReviewEvent> for CommitReview {}

/// The agent's call, as it came.
pub struct CommitCall {
    pub message: String,
    pub paths: Vec<String>,
    /// Another checkout of the project's repository to commit in.
    pub folder: Option<String>,
    /// What the other sessions changed and did not commit.
    pub others: Vec<Uncommitted>,
    pub reply: Sender<Reply>,
}

/// A call whose message passed the rules, with the files it takes.
pub(crate) struct Pending {
    pub project: PathBuf,
    pub paths: Vec<String>,
    pub files: Vec<File>,
    /// The branch it goes on; `None` when none is checked out.
    pub branch: Option<String>,
    pub sent: String,
    pub cleaned: String,
    pub reply: Sender<Reply>,
    /// What the message is held to as it is committed.
    pub rules: MessageRules,
    /// Where it goes once committed; `None` keeps it here.
    pub push: Option<PushSettings>,
    pub editing: Option<Entity<Project>>,
}

impl CommitReview {
    pub(crate) fn new(asked: Pending, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cleaned = asked.cleaned;
        let message = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(MESSAGE_ROWS.0, MESSAGE_ROWS.1)
                .default_value(cleaned.clone())
        });
        let note = cx.new(|cx| {
            InputState::new(window, cx).placeholder("A note for the agent, if you reject it")
        });
        let typed = cx.subscribe_in(&message, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter {
                secondary: true, ..
            } = event
            {
                this.commit(window, cx);
            }
        });
        Self {
            project: asked.project,
            paths: asked.paths,
            files: asked.files,
            branch: asked.branch,
            asked: asked.sent,
            rules: asked.rules,
            push: asked.push,
            editing: asked.editing,
            message,
            offered: cleaned,
            note,
            reply: asked.reply,
            error: None,
            tries: 0,
            committing: None,
            focus: cx.focus_handle(),
            _typed: typed,
        }
    }

    pub(crate) fn message(&self) -> Entity<TextareaState> {
        self.message.clone()
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.committing.is_some() || self.taken() == 0 {
            return;
        }
        let message = match checked(&self.message.read(cx).value(), &self.rules) {
            Ok(message) => message,
            Err(problems) => return self.refused(problems, cx),
        };
        let project = self.project.clone();
        let (paths, files) = (self.paths.clone(), self.files.clone());
        let sent = message.clone();
        let running =
            cx.background_spawn(async move { commit_taken(&project, &sent, &paths, &files) });
        self.committing = Some(cx.spawn_in(window, async move |this, cx| {
            let result = running.await.map_err(|error| format!("{error:#}"));
            let _ = this.update_in(cx, |this, window, cx| {
                this.committed(result, &message, window, cx);
            });
        }));
        cx.notify();
    }

    fn committed(
        &mut self,
        result: Result<String, String>,
        message: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.committing = None;
        match result {
            Ok(id) => {
                let _ =
                    self.reply
                        .try_send(committed_reply(&id, message, &self.asked, &self.files));
                if let Some(push) = self.push.clone() {
                    crate::pushing::push_in_background(self.project.clone(), push, window, cx);
                }
                cx.emit(CommitReviewEvent::Closed { committed: true });
            }
            // A hook refused, say: the user may fix it and try again.
            Err(error) => self.refused(error, cx),
        }
        cx.notify();
    }

    fn refused(&mut self, why: String, cx: &mut Context<Self>) {
        self.error = Some(why.into());
        self.tries += 1;
        cx.notify();
    }

    fn reject(&mut self, cx: &mut Context<Self>) {
        let _ = self.reply.try_send(Reply::failed(self.rejection(cx)));
        cx.emit(CommitReviewEvent::Closed { committed: false });
    }

    /// What the agent hears of it, with what the user wrote meanwhile.
    fn rejection(&self, cx: &App) -> String {
        let mut said = "The user rejected the commit; nothing was committed.".to_owned();
        let note = self.note.read(cx).value();
        if note.trim().is_empty() {
            said.push_str(" Ask them what they want changed.");
        } else {
            said.push_str(" They said: ");
            said.push_str(note.trim());
        }
        if self.is_edited(cx) {
            said.push_str("\n\nThey had changed the message, so start from it:\n\n");
            said.push_str(self.message.read(cx).value().trim());
        }
        said
    }

    fn is_edited(&self, cx: &App) -> bool {
        self.message.read(cx).value().trim() != self.offered.trim()
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        cx.stop_propagation();
        self.back(window, cx);
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Pressed out of habit to leave a text, it must not throw it away.
        let writing = !self.focus.is_focused(window) && self.is_edited(cx);
        if writing {
            self.focus.focus(window, cx);
        } else {
            self.reject(cx);
        }
    }
}

/// What the agent hears of a commit made: its id, and the message when it
/// is not the one sent.
pub(crate) fn committed_reply(id: &str, message: &str, asked: &str, files: &[File]) -> Reply {
    let short = id.get(..7).unwrap_or(id);
    let subject = message.lines().next().unwrap_or_default();
    let mut said = if message == asked.trim() {
        format!("Committed {short}: {subject}")
    } else {
        format!("Committed {short} with this message:\n\n{message}")
    };
    let left: Vec<&str> = files
        .iter()
        .filter(|file| !file.taken)
        .map(|file| file.path.as_str())
        .collect();
    if !left.is_empty() {
        let left = left.join(", ");
        said.push_str("\n\nLeft out of it, as the user chose or another session changed them: ");
        said.push_str(&left);
    }
    Reply::text(said)
}

#[cfg(test)]
mod tests;
