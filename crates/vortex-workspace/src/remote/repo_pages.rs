//! What a phone sees and does of a session's repository: its history, what
//! is not committed, and committing and pushing that. A commit is held to
//! the same rules as one made on the computer.

use std::path::{Path, PathBuf};

use anyhow::bail;
use gpui_kit::{AppContext as _, Context};
use vortex_git::{Area, Change, Status};
use vortex_remote::{ChangedFile, Changes, CommitInfo, FromPhone, ToPhone};
use vortex_settings::{GitSettings, PushSettings};

use super::{Hub, pages::Page};
use crate::{commit_review, pushing::is_protected, repo_status::RepoStatus};

/// How many commits the history lists.
const COMMITS: usize = 60;
/// How many files the list holds; the rest are committed on the computer.
const FILES: usize = 300;

impl Hub {
    pub(super) fn on_repo_request(&mut self, message: FromPhone, cx: &mut Context<Self>) {
        match message {
            FromPhone::History { session } => self.send_history(&session, cx),
            FromPhone::Commit { session, id } => self.send_commit(&session, id, cx),
            FromPhone::Changes { session } => self.send_changes(&session, cx),
            FromPhone::Change { session, path } => self.send_change(&session, path, cx),
            FromPhone::MakeCommit {
                session,
                files,
                message,
            } => self.commit(&session, files, &message, cx),
            FromPhone::Push { session, sure } => self.push(&session, sure, cx),
            other => self.on_control(other, cx),
        }
    }

    fn send_history(&self, session: &str, cx: &mut Context<Self>) {
        // The status is read only while the desktop's own side panel shows
        // it, and the phone's Git page shows it too.
        self.read_repo(session, cx);
        let Some(root) = self.repo_root(session, cx) else {
            self.refuse("This session has no repository to show.".to_owned());
            return;
        };
        let read = cx.background_spawn(async move { vortex_git::log(&root, COMMITS) });
        let session = session.to_owned();
        cx.spawn(async move |hub, cx| {
            let Ok(commits) = read.await else {
                let _ = hub.update(cx, |hub, _| hub.refuse("Cannot read the history.".into()));
                return;
            };
            let commits = commits
                .into_iter()
                .map(|commit| CommitInfo {
                    id: commit.id,
                    subject: commit.subject,
                    author: commit.author,
                    date: commit.date,
                    refs: commit.refs,
                })
                .collect();
            let _ = hub.update(cx, |hub, _| hub.tell(ToPhone::History { session, commits }));
        })
        .detach();
    }

    fn send_commit(&self, session: &str, id: String, cx: &mut Context<Self>) {
        // An id goes to git as an argument: only a hash may.
        let hash = (4..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit());
        let Some(root) = self.repo_root(session, cx).filter(|_| hash) else {
            self.refuse("That commit cannot be shown.".to_owned());
            return;
        };
        let read = {
            let id = id.clone();
            cx.background_spawn(async move {
                let patch = vortex_git::show(&root, &id)?;
                let stat = vortex_git::stat(&root, &id)?;
                anyhow::Ok((patch, stat))
            })
        };
        let session = session.to_owned();
        cx.spawn(async move |hub, cx| {
            let result = read.await;
            let _ = hub.update(cx, |hub, _| {
                let text = match result {
                    Ok((patch, stat)) => format!(
                        "{} files, +{} −{}\n\n{patch}",
                        stat.files, stat.added, stat.removed
                    ),
                    Err(error) => format!("Cannot read the commit: {error:#}"),
                };
                let page = Page {
                    key: format!("commit:{id}"),
                    title: id.chars().take(7).collect(),
                    text,
                    picture: None,
                };
                hub.send_page(&session, page);
            });
        })
        .detach();
    }

    /// Reads the repository of `session`'s project again; its meter follows.
    pub(super) fn read_repo(&self, session: &str, cx: &mut Context<Self>) {
        let Some(panel) = self.find(session).and_then(|chat| chat.panel.upgrade()) else {
            return;
        };
        let repo = panel.read(cx).project().read(cx).repo().clone();
        repo.update(cx, RepoStatus::refresh);
    }

    fn git_settings(&self, session: &str, cx: &Context<Self>) -> Option<GitSettings> {
        let panel = self.find(session)?.panel.upgrade()?;
        Some(panel.read(cx).settings(cx).git)
    }

    fn repo_root(&self, session: &str, cx: &Context<Self>) -> Option<PathBuf> {
        let panel = self.find(session)?.panel.upgrade()?;
        let project = panel.read(cx).project().read(cx);
        Some(project.repo().read(cx).project().to_path_buf())
    }

    /// The files that are not committed, and what may be done with them.
    fn send_changes(&self, session: &str, cx: &mut Context<Self>) {
        let root = self.repo_root(session, cx);
        let Some((root, git)) = root.zip(self.git_settings(session, cx)) else {
            return self.refuse("This session has no repository to show.".to_owned());
        };
        let read = cx.background_spawn(async move {
            let status = vortex_git::status(&root)?;
            anyhow::Ok(changes(&status, &git.push))
        });
        let session = session.to_owned();
        cx.spawn(async move |hub, cx| {
            let read = read.await;
            let _ = hub.update(cx, |hub, _| match read {
                Ok(changes) => hub.tell(ToPhone::Changes(Box::new(Changes { session, ..changes }))),
                Err(error) => hub.refuse(format!("Cannot read the repository: {error:#}")),
            });
        })
        .detach();
    }

    /// The lines one file that is not committed changes.
    fn send_change(&self, session: &str, path: String, cx: &mut Context<Self>) {
        let Some(root) = self.repo_root(session, cx) else {
            return self.refuse("This session has no repository to show.".to_owned());
        };
        let wanted = PathBuf::from(&path);
        let read = cx.background_spawn(async move { diff(&root, &wanted) });
        let session = session.to_owned();
        cx.spawn(async move |hub, cx| {
            let text = match read.await {
                Ok(text) => text,
                Err(error) => format!("Cannot read the changes: {error:#}"),
            };
            let page = Page {
                key: format!("change:{path}"),
                title: path,
                text,
                picture: None,
            };
            let _ = hub.update(cx, |hub, _| hub.send_page(&session, page));
        })
        .detach();
    }

    fn commit(&self, session: &str, files: Vec<String>, message: &str, cx: &mut Context<Self>) {
        let root = self.repo_root(session, cx);
        let Some((root, git)) = root.zip(self.git_settings(session, cx)) else {
            return self.refuse("This session has no repository to commit in.".to_owned());
        };
        let message = commit_review::message_rules(&git.commit)
            .and_then(|rules| commit_review::checked(message, &rules));
        let message = match message {
            Ok(message) => message,
            Err(problems) => return self.refuse(problems),
        };
        let made = cx.background_spawn(async move {
            let id = commit(&root, &files, &message)?;
            let short = id.get(..7).unwrap_or(&id);
            Ok(format!("Committed {short}."))
        });
        finish(session, "Nothing was committed", made, cx);
    }

    fn push(&self, session: &str, sure: bool, cx: &mut Context<Self>) {
        let root = self.repo_root(session, cx);
        let Some((root, git)) = root.zip(self.git_settings(session, cx)) else {
            return self.refuse("This session has no repository to push.".to_owned());
        };
        let pushed = cx.background_spawn(async move { push(&root, &git.push, sure) });
        finish(session, "Not pushed", pushed, cx);
    }
}

/// Tells the phone what came of `work`, and what the repository holds
/// then.
fn finish(
    session: &str,
    failed: &'static str,
    work: gpui_kit::Task<anyhow::Result<String>>,
    cx: &mut Context<Hub>,
) {
    let session = session.to_owned();
    cx.spawn(async move |hub, cx| {
        let done = work.await;
        let _ = hub.update(cx, |hub, cx| {
            match done {
                Ok(text) => hub.tell(ToPhone::Done { text }),
                Err(error) => hub.refuse(format!("{failed}: {error:#}")),
            }
            hub.read_repo(&session, cx);
            hub.send_changes(&session, cx);
            hub.send_history(&session, cx);
        });
    })
    .detach();
}

/// What a phone is shown of `status`, for a session it fills in.
fn changes(status: &Status, push: &PushSettings) -> Changes {
    let conflicted = |path: &str| {
        let mut changes = status.changes.iter();
        changes.any(|it| it.area == Area::Conflicted && vortex_sys::slashed(&it.path) == path)
    };
    let files = commit_review::files(status, &[]).into_iter().take(FILES);
    let branch = status.branch.clone().unwrap_or_default();
    let unpushed = status.upstream.is_none() || status.ahead > 0;
    Changes {
        session: String::new(),
        files: files
            .map(|file| ChangedFile {
                conflicted: conflicted(&file.path),
                letter: file.letter.to_string(),
                added: file.added,
                removed: file.removed,
                path: file.path,
            })
            .collect(),
        ahead: status.ahead,
        pushes: !branch.is_empty() && unpushed && vortex_git::has_remote(&status.root),
        protected: is_protected(&branch, push),
        branch,
    }
}

/// How the file at `path`, from the repository's top, differs from the last
/// commit, staged or not.
fn diff(project: &Path, path: &Path) -> anyhow::Result<String> {
    let status = vortex_git::status(project)?;
    let of_path: Vec<&Change> = status.changes.iter().filter(|it| it.path == path).collect();
    let [first, rest @ ..] = of_path.as_slice() else {
        bail!("it has no changes any more");
    };
    if rest.is_empty() {
        return vortex_git::diff(&status.root, first);
    }
    // Staged and changed again since: against the last commit, as one with
    // two sides is read.
    let whole = Change {
        area: Area::Conflicted,
        ..(*first).clone()
    };
    vortex_git::diff(&status.root, &whole)
}

fn commit(project: &Path, files: &[String], message: &str) -> anyhow::Result<String> {
    let status = vortex_git::status(project)?;
    let listed = commit_review::files(&status, &[]);
    let mut paths = Vec::new();
    for path in files {
        let Some(file) = listed.iter().find(|file| &file.path == path) else {
            bail!("{path} has no changes any more");
        };
        if vortex_git::holds_secrets(Path::new(path)) {
            bail!("{path} may hold secrets, so it is committed on the computer");
        }
        paths.push(file.path.clone());
        paths.extend(file.original.clone());
    }
    if paths.is_empty() {
        bail!("no file was chosen");
    }
    let conflicted = |it: &&Change| it.area == Area::Conflicted;
    if status.ongoing.is_some() || status.changes.iter().any(|it| conflicted(&it)) {
        bail!("a merge or a rebase is under way, which is finished on the computer");
    }
    vortex_git::commit_paths(&status.root, message, &paths)
}

fn push(project: &Path, push: &PushSettings, sure: bool) -> anyhow::Result<String> {
    let status = vortex_git::status(project)?;
    let Some(branch) = status.branch.as_deref() else {
        bail!("no branch is checked out");
    };
    if is_protected(branch, push) && !sure {
        bail!("{branch} is protected");
    }
    let upstream = status.upstream.as_deref();
    vortex_git::push(&status.root, branch, upstream, &push.remote)?;
    Ok(format!("Pushed {branch}."))
}
