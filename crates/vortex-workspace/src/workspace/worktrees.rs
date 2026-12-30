//! A new chat on a worktree of its own, beside the user's checkout, on
//! branch `vortex/<name>`. It is kept with Vortex's data, in
//! `worktrees/<repository>/<name>`, or beside the project.

use std::{
    hash::{DefaultHasher, Hash as _, Hasher as _},
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, Task, Window,
    component::{WindowExt as _, notification::Notification},
};

use super::{
    Workspace,
    chats::{Place, focus},
};
use vortex_settings::WorktreeFolder;

use crate::{
    chat_panel::ChatPanel,
    config,
    ended_worktrees::EndedWorktrees,
    new_worktree::{self, Chosen, New, Offered},
};

impl Workspace {
    pub(super) fn new_worktree_chat(
        &mut self,
        from: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = from.read(cx).project().read(cx).root().to_path_buf();
        self.make_worktree_chat(project, New::default(), window, cx);
    }

    /// Asks where the worktree starts and what it is called, or which one
    /// that is there to go on in.
    pub(super) fn ask_worktree(
        from: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = from.read(cx).project().read(cx).root().to_path_buf();
        let folder = project.clone();
        let read = cx.background_spawn(async move { offered(&folder) });
        cx.spawn_in(window, async move |this, cx| {
            let offered = read.await;
            let answer = move |chosen, window: &mut Window, cx: &mut App| {
                let from = project.clone();
                let _ = this.update(cx, |this, cx| this.open_chosen(from, chosen, window, cx));
            };
            let _ = cx.update(|window, cx| match offered {
                Ok(offered) => new_worktree::ask(offered, answer, window, cx),
                Err(error) => {
                    let error = format!("No worktree: {error:#}");
                    window.push_notification(Notification::error(error), cx);
                }
            });
        })
        .detach();
    }

    fn open_chosen(
        &mut self,
        project: PathBuf,
        chosen: Chosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match chosen {
            Chosen::New(new) => self.make_worktree_chat(project, new, window, cx),
            Chosen::There(folder) => self.add_chat_in(&folder, window, cx),
        }
    }

    fn add_chat_in(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project_at(folder, window, cx);
        let chat = self.add_chat(Place::Tab, &project, window, cx);
        focus(&chat, window, cx);
    }

    /// Makes the worktree that `folder` was in again if it was taken away,
    /// and goes on with `then` once it is there. `false` when `folder` is
    /// there or was in none.
    pub(super) fn back_in_worktree(
        &mut self,
        folder: &Path,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ended = EndedWorktrees::in_dir(self.data_dir.as_deref());
        let gone = (!folder.is_dir()).then(|| ended.at(folder)).flatten();
        let Some(worktree) = gone else {
            return false;
        };
        let made = cx.background_spawn(async move { vortex_git::restore_worktree(&worktree) });
        cx.spawn_in(window, async move |this, cx| {
            let made = made.await;
            let _ = this.update_in(cx, |this, window, cx| match made {
                Ok(()) => {
                    then(this, window, cx);
                    // Its pages may still say that the folder is gone.
                    this.refresh_project(window, cx);
                }
                Err(error) => {
                    let error = format!("The session's worktree cannot be made again: {error:#}");
                    window.push_notification(Notification::error(error), cx);
                }
            });
        })
        .detach();
        true
    }

    /// Makes a worktree of `project`, by the time when it is given no name.
    pub(super) fn make_worktree(
        &self,
        project: PathBuf,
        New { start, name }: New,
        cx: &Context<Self>,
    ) -> Task<anyhow::Result<PathBuf>> {
        let Some(data) = self.data_dir.clone() else {
            let missing = "worktrees are kept with Vortex's data, which this window has none of";
            return Task::ready(Err(anyhow::anyhow!(missing)));
        };
        let settings = config::settings_at(&project, cx).git.worktrees;
        let by_time = || jiff::Zoned::now().strftime("%Y%m%d-%H%M%S").to_string();
        let name = name.map_or_else(by_time, |name| as_branch(&name));
        cx.background_spawn(async move {
            let into = match settings {
                WorktreeFolder::Vortex => with_data(&project, &data)?,
                WorktreeFolder::BesideProject => beside(&project)?,
            };
            make(&project, &into, &name, start.as_deref())
        })
    }

    fn make_worktree_chat(
        &mut self,
        project: PathBuf,
        new: New,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let made = self.make_worktree(project, new, cx);
        cx.spawn_in(window, async move |this, cx| {
            let made = made.await;
            let _ = this.update_in(cx, |this, window, cx| match made {
                Ok(folder) => this.add_chat_in(&folder, window, cx),
                Err(error) => {
                    let error = format!("No worktree: {error:#}");
                    window.push_notification(Notification::error(error), cx);
                }
            });
        })
        .detach();
    }
}

fn offered(project: &Path) -> anyhow::Result<Offered> {
    let branches = vortex_git::branches(project)?;
    let current = branches.iter().find(|branch| branch.current);
    let current = current.map(|branch| branch.name.clone());
    let local = branches.into_iter().map(|branch| branch.name);
    let remote = vortex_git::remote_branches(project)?;
    Ok(Offered {
        current,
        branches: local.chain(remote).collect(),
        there: vortex_git::other_checkouts(project)?,
    })
}

/// `name` as a branch can be called: words joined by hyphens.
fn as_branch(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join("-")
}

/// Where Vortex keeps the worktrees of the repository `project` is in.
fn with_data(project: &Path, data: &Path) -> anyhow::Result<PathBuf> {
    let main = vortex_git::top_folder(project)?;
    let mut hasher = DefaultHasher::new();
    main.hash(&mut hasher);
    Ok(data
        .join("worktrees")
        .join(format!("{:016x}", hasher.finish())))
}

/// `<repository>-worktrees`, in the folder the repository is in.
fn beside(project: &Path) -> anyhow::Result<PathBuf> {
    let main = vortex_git::top_folder(project)?;
    let name = main.file_name().context("the repository has no name")?;
    let name = format!("{}-worktrees", name.to_string_lossy());
    Ok(main.with_file_name(name))
}

/// Makes the worktree in `into`, returning the folder in it that matches
/// `project`.
fn make(project: &Path, into: &Path, name: &str, start: Option<&str>) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(into)?;
    // A name such as `fix/login` is one folder all the same.
    let path = into.join(name.replace('/', "-"));
    let (_, folder) = vortex_git::create_worktree(project, &path, name, start)?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_words_becomes_a_branch() {
        assert_eq!(as_branch(" Fix  the login "), "Fix-the-login");
        assert_eq!(as_branch("fix/login"), "fix/login");
    }
}
