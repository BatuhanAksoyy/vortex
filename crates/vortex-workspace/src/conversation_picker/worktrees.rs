//! The conversations held in the project's worktrees, over its own: a
//! worktree with work stays when its tab closes, and this is the way back.
//! So are those whose worktree was taken away since.

use std::path::Path;

use gpui_kit::{App, AppContext as _, Context};
use vortex_agent::PastSession;
use vortex_chat::Backends;

use super::{
    ConversationPicker,
    menu::{Held, Worktree},
};
use crate::session_list::merged;

impl ConversationPicker {
    /// Lists what is held of the worktrees of the repository the project is
    /// in, once read.
    pub(super) fn read_worktrees(&mut self, cx: &mut Context<Self>) {
        let Some(backends) = self.backends.clone() else {
            return;
        };
        let project = self.project.clone();
        // Not in a repository, there are none.
        let found = cx.background_spawn(async move {
            let main = vortex_git::main_folder(&project)?;
            anyhow::Ok((main, vortex_git::kept_worktrees(&project)?))
        });
        self.kept_load = Some(cx.spawn(async move |this, cx| {
            let Ok((main, trees)) = found.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| this.add_ended(&main, &backends, cx));
            for (branch, folder) in trees {
                let listing = merged(&backends, &folder);
                let listed = cx.background_spawn(listing).await.sessions;
                let _ = this.update(cx, |this, cx| this.add_kept(listed, &folder, &branch, cx));
            }
        }));
    }

    fn add_kept(
        &mut self,
        sessions: Vec<PastSession>,
        folder: &Path,
        branch: &str,
        cx: &mut Context<Self>,
    ) {
        self.kept.extend(sessions.into_iter().map(|session| Held {
            session,
            worktree: Some(Worktree {
                folder: folder.to_path_buf(),
                branch: branch.to_owned(),
                ended: false,
            }),
        }));
        self.listed_more(cx);
    }

    /// Adds those whose worktree of the repository at `main` is gone.
    fn add_ended(&mut self, main: &Path, backends: &Backends, cx: &mut Context<Self>) {
        let ended = self.sessions.read(cx).ended().of(main).into_iter();
        let held = ended.filter_map(|ended| {
            let mut agents = backends.iter().map(|backend| backend.name());
            let session = PastSession {
                agent: agents.find(|name| *name == ended.agent)?,
                id: ended.session,
                title: ended.title,
                updated_at: ended.at,
                open_elsewhere: false,
            };
            let worktree = Worktree {
                folder: ended.folder,
                branch: ended.branch,
                ended: true,
            };
            Some(Held {
                session,
                worktree: Some(worktree),
            })
        });
        self.kept.extend(held);
        self.listed_more(cx);
    }

    fn listed_more(&mut self, cx: &mut Context<Self>) {
        let newest = |kept: &Held| std::cmp::Reverse(kept.session.updated_at);
        self.kept.sort_by_key(newest);
        self.name_kept(cx);
        self.tell_apart(cx);
        // They are searched too.
        self.look(cx);
    }

    /// Shows them by the names the user gave them.
    pub(super) fn name_kept(&mut self, cx: &App) {
        let list = self.sessions.read(cx);
        for kept in &mut self.kept {
            if let Some(name) = list.name(&kept.session.id) {
                name.clone_into(&mut kept.session.title);
            }
        }
    }
}
