//! The conversations held in the project's worktrees, over its own: a
//! worktree with work stays when its tab closes, and this is the way back.

use std::path::{Path, PathBuf};

use gpui_kit::{AnyElement, AppContext as _, Context, IntoElement as _, Window};
use vortex_agent::PastSession;
use vortex_chat::Backends;

use super::ConversationPicker;
use crate::session_list::{heading, merged};

pub(super) struct Kept {
    session: PastSession,
    /// The worktree's folder and branch.
    folder: PathBuf,
    branch: String,
}

impl ConversationPicker {
    /// Lists what `backends` hold of the worktrees of the repository
    /// `project` is in, once read.
    pub fn with_worktrees_of(
        mut self,
        project: &Path,
        backends: Option<&Backends>,
        cx: &mut Context<Self>,
    ) -> Self {
        let Some(backends) = backends.cloned() else {
            return self;
        };
        let project = project.to_path_buf();
        // Not in a repository, there are none.
        let found = cx.background_spawn(async move { vortex_git::kept_worktrees(&project) });
        self.kept_load = Some(cx.spawn(async move |this, cx| {
            for (branch, folder) in found.await.unwrap_or_default() {
                let listings = (backends.iter())
                    .map(|backend| backend.past_sessions(&folder))
                    .collect();
                let listed = cx.background_spawn(merged(listings)).await;
                let listed = listed.unwrap_or_default();
                let _ = this.update(cx, |this, cx| this.add_kept(listed, &folder, &branch, cx));
            }
        }));
        self
    }

    fn add_kept(
        &mut self,
        sessions: Vec<PastSession>,
        folder: &Path,
        branch: &str,
        cx: &mut Context<Self>,
    ) {
        self.kept.extend(sessions.into_iter().map(|session| Kept {
            session,
            folder: folder.to_path_buf(),
            branch: branch.to_owned(),
        }));
        let newest = |kept: &Kept| std::cmp::Reverse(kept.session.updated_at);
        self.kept.sort_by_key(newest);
        cx.notify();
    }

    /// Those `matches` holds for, under a heading.
    pub(super) fn kept_rows(
        &self,
        matches: impl Fn(&PastSession) -> bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let shown = self.kept.iter().filter(|kept| matches(&kept.session));
        let mut rows: Vec<_> = shown
            .map(|kept| {
                let worktree = Some((kept.folder.as_path(), kept.branch.as_str()));
                self.row(&kept.session, worktree, window, cx)
            })
            .collect();
        if !rows.is_empty() {
            rows.insert(0, heading("In worktrees", cx).into_any_element());
        }
        rows
    }
}
