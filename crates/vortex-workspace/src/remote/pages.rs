//! The pages a phone asks for beyond the rows: a subagent's whole account,
//! the repository's history and what a commit changed. Each is read when
//! asked, never on a flush, since the relay bills every message.

use std::path::PathBuf;

use gpui_kit::{AppContext as _, Context};
use vortex_chat::RemoteProcess;
use vortex_remote::{CommitInfo, FromPhone, ProcessRow, ToPhone};

use super::Hub;
use crate::repo_status::RepoStatus;

/// A page is cut here, with a note, so one answer stays well inside a frame.
const PAGE_BYTES: usize = 64 * 1024;
/// How many commits the history lists.
const COMMITS: usize = 60;

impl Hub {
    /// Answers a request for a page: a subagent's, the history or a commit.
    pub(super) fn on_page_request(&self, message: FromPhone, cx: &mut Context<Self>) {
        match message {
            FromPhone::Subagent { session, entry } => self.send_subagent(&session, entry, cx),
            FromPhone::History { session } => self.send_history(&session, cx),
            FromPhone::Processes { session } => self.send_processes(&session, cx),
            FromPhone::Commit { session, id } => self.send_commit(&session, id, cx),
            _ => {}
        }
    }

    pub(super) fn send_subagent(&self, session: &str, entry: u64, cx: &mut Context<Self>) {
        let page = self
            .chat_of(session, cx)
            .and_then(|(chat, _)| chat.read(cx).remote_subagent_page(entry));
        let (title, text) = page.unwrap_or_else(|| {
            (
                "Agent".to_owned(),
                "Vortex no longer has this agent.".to_owned(),
            )
        });
        self.send_page(session, format!("subagent:{entry}"), title, &text);
    }

    pub(super) fn send_processes(&self, session: &str, cx: &mut Context<Self>) {
        let page = self.chat_of(session, cx).and_then(|(chat, _)| {
            let meter = chat.read(cx).process_meter()?.clone();
            meter.read(cx).remote_page(cx)
        });
        let (listed, more) = page.unwrap_or_default();
        self.tell(ToPhone::Processes {
            session: session.to_owned(),
            processes: listed.into_iter().map(process_row).collect(),
            more,
        });
    }

    pub(super) fn send_history(&self, session: &str, cx: &mut Context<Self>) {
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

    pub(super) fn send_commit(&self, session: &str, id: String, cx: &mut Context<Self>) {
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
                let title = id.chars().take(7).collect();
                hub.send_page(&session, format!("commit:{id}"), title, &text);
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

    fn repo_root(&self, session: &str, cx: &Context<Self>) -> Option<PathBuf> {
        let panel = self.find(session)?.panel.upgrade()?;
        let project = panel.read(cx).project().read(cx);
        Some(project.repo().read(cx).project().to_path_buf())
    }

    fn send_page(&self, session: &str, key: String, title: String, text: &str) {
        self.tell(ToPhone::Page {
            session: session.to_owned(),
            key,
            title,
            text: cut(text),
        });
    }

    fn tell(&self, message: ToPhone) {
        if let Some(connection) = &self.remote {
            connection.remote.send(message);
        }
    }
}

fn process_row(process: RemoteProcess) -> ProcessRow {
    ProcessRow {
        pid: process.pid,
        depth: process.depth,
        name: process.name,
        command: process.command,
        cpu: process.cpu,
        memory: process.memory,
        up: process.up,
        cwd: process.cwd,
    }
}

/// `text` as long as a page keeps, at a line where it can.
fn cut(text: &str) -> String {
    if text.len() <= PAGE_BYTES {
        return text.to_owned();
    }
    let mut end = PAGE_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let kept = &text[..end];
    let kept = kept.rfind('\n').map_or(kept, |at| &kept[..at]);
    format!("{kept}\n\n… cut here; the rest is in Vortex.")
}

#[cfg(test)]
mod tests {
    use super::{PAGE_BYTES, cut};

    #[test]
    fn a_long_page_is_cut_at_a_line_and_says_so() {
        let text = "ä\n".repeat(PAGE_BYTES);
        let page = cut(&text);
        assert!(page.len() < PAGE_BYTES + 64);
        assert!(page.ends_with("the rest is in Vortex."));
        assert_eq!(cut("short"), "short");
    }
}
