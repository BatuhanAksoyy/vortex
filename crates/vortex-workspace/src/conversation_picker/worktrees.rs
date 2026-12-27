//! The conversations held in the project's worktrees, over its own: a
//! worktree with work stays when its tab closes, and this is the way back.

use std::path::Path;

use gpui_kit::{App, AppContext as _, Context};
use vortex_agent::PastSession;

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
        let found = cx.background_spawn(async move { vortex_git::kept_worktrees(&project) });
        self.kept_load = Some(cx.spawn(async move |this, cx| {
            for (branch, folder) in found.await.unwrap_or_default() {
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
            }),
        }));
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
