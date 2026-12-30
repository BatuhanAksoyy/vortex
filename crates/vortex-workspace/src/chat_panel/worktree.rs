//! A chat working in a worktree Vortex made for it: a strip over the chat
//! names its branch and the one it started from, and ends it by merging the
//! work back or throwing it away. Either way the tab closes with it.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, SharedString, Task, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Disableable as _, Icon, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        notification::Notification,
        tooltip::Tooltip,
        v_flex,
    },
    div,
};
use vortex_chat::{
    alert,
    scale::{ScaledButton as _, ScaledIcon as _, ScaledText as _},
};
use vortex_git::Worktree;

use super::{ChatPanel, ChatPanelEvent};
use crate::ended_worktrees::{Ended, Shown};

/// The worktree the chat's folder lies in, once read, and an end running.
#[derive(Default)]
pub(super) struct WorktreeState {
    worktree: Option<Worktree>,
    read: Option<Task<()>>,
    ending: Option<Task<()>>,
    /// Why the last end did not go through.
    error: Option<SharedString>,
}

#[derive(Clone, Copy)]
enum End {
    Merge,
    Discard,
}

impl ChatPanel {
    /// Reads whether the chat's folder is a Vortex worktree.
    pub(super) fn read_worktree(&mut self, cx: &mut Context<Self>) {
        let folder = self.project.read(cx).root().to_path_buf();
        let read = cx.background_spawn(async move { vortex_git::worktree_of(&folder) });
        self.worktree.read = Some(cx.spawn(async move |this, cx| {
            let worktree = read.await.ok().flatten();
            let _ = this.update(cx, |this, cx| {
                this.worktree.worktree = worktree;
                cx.notify();
            });
        }));
    }

    /// Once the tab is closed, takes its worktree away if nothing was done
    /// there; one with work stays, and the user is told where to find it. The
    /// folder is read again, as the tab may close before `read_worktree` is
    /// back.
    pub(super) fn drop_unused_worktree(&self, window: &Window, cx: &mut Context<Self>) {
        let folder = self.project.read(cx).root().to_path_buf();
        let (shown, sessions) = (self.shown(cx), self.project.read(cx).sessions().downgrade());
        let left = cx.background_spawn(async move {
            drop_unused(&folder).unwrap_or_else(|error| {
                let folder = folder.display();
                log::warn!("cannot remove the worktree at {folder}: {error:#}");
                Left::Nothing
            })
        });
        window
            .spawn(cx, async move |cx| {
                let branch = match left.await {
                    Left::Work(branch) => branch,
                    Left::Gone(worktree) => {
                        let ended = shown.map(|shown| Ended::new(shown, worktree));
                        let _ = sessions.update(cx, |list, _| list.worktrees_ended(ended));
                        return;
                    }
                    Left::Nothing => return,
                };
                let said = format!(
                    "This session's work is kept on {branch}. Open it again from the project's \
                     sessions."
                );
                let _ = cx.update(|window, cx| {
                    window.push_notification(Notification::info(said), cx);
                });
            })
            .detach();
    }

    /// The session the tab shows, once something was said in it.
    fn shown(&self, cx: &App) -> Option<Shown> {
        let chat = self.chat.read(cx);
        let session = chat.session_id().filter(|_| !chat.is_blank())?;
        Some(Shown {
            session: session.to_owned(),
            agent: chat.agent_name(),
            title: chat.title().unwrap_or("Untitled").to_owned(),
            folder: chat.cwd().to_owned(),
        })
    }

    fn ask_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(worktree) = &self.worktree.worktree else {
            return;
        };
        let view = cx.entity().downgrade();
        let title = format!("Discard {}?", worktree.branch);
        let discard = move |window: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |this, cx| this.end(End::Discard, window, cx));
        };
        let lost = "Its changes and commits are deleted, and the worktree's folder with them.";
        alert::confirm(title, lost, ("Discard", discard), window, cx);
    }

    fn end(&mut self, end: End, window: &mut Window, cx: &mut Context<Self>) {
        let Some(worktree) = self.worktree.worktree.clone() else {
            return;
        };
        if self.worktree.ending.is_some() {
            return;
        }
        self.worktree.error = None;
        let done = matches!(end, End::Merge)
            .then(|| format!("Merged {} into {}.", worktree.branch, worktree.base));
        let ending = cx.background_spawn(async move {
            match end {
                End::Merge => vortex_git::merge_worktree(&worktree),
                End::Discard => vortex_git::discard_worktree(&worktree),
            }
        });
        self.worktree.ending = Some(cx.spawn_in(window, async move |this, cx| {
            let result = ending.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.ended(result.map(|()| done), window, cx);
            });
        }));
        cx.notify();
    }

    /// Closes the tab once the worktree is gone; says why when it is not.
    fn ended(
        &mut self,
        result: anyhow::Result<Option<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.worktree.ending = None;
        match result {
            Ok(said) => {
                let ended = self.shown(cx).zip(self.worktree.worktree.clone());
                if let Some((shown, worktree)) = ended {
                    let sessions = self.project.read(cx).sessions().read(cx);
                    sessions.worktrees_ended([Ended::new(shown, worktree)]);
                }
                if let Some(said) = said {
                    window.push_notification(Notification::success(said), cx);
                }
                cx.emit(ChatPanelEvent::WorktreeGone);
            }
            Err(error) => self.worktree.error = Some(format!("{error:#}").into()),
        }
        cx.notify();
    }

    /// Tells the tab of a worktree from its project's own.
    pub(super) fn worktree_mark(&self) -> Option<impl IntoElement + use<>> {
        let branch: SharedString = self.worktree.worktree.as_ref()?.branch.clone().into();
        let mark = div()
            .id("chat-worktree-mark")
            .test_support()
            .child(Icon::new(Lucide::FolderGit2).in_row())
            .tooltip(move |window, cx| Tooltip::new(branch.clone()).build(window, cx));
        Some(mark)
    }

    /// `None` unless the chat works in a Vortex worktree.
    pub(super) fn render_worktree(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let worktree = self.worktree.worktree.as_ref()?;
        let theme = cx.theme();
        let ending = self.worktree.ending.is_some();
        let merge: SharedString = format!("Merge into {}", worktree.base).into();
        let row = h_flex()
            .gap_2()
            .text_color(theme.muted_foreground)
            .child(Icon::new(Lucide::FolderGit2).in_row())
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(worktree.branch.clone()),
            )
            .child(format!("from {}", worktree.base))
            .child(div().flex_1())
            .child(
                Button::new("chat-worktree-discard")
                    .ghost()
                    .control()
                    .label("Discard")
                    .disabled(ending)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_discard(window, cx))),
            )
            .child(
                Button::new("chat-worktree-merge")
                    .control()
                    .label(merge)
                    .loading(ending)
                    .on_click(cx.listener(|this, _, window, cx| this.end(End::Merge, window, cx))),
            );
        // Under the buttons it is about, until the next try: a notification
        // would cover them and be gone before the files in it are looked at.
        let error = self.worktree.error.clone().map(|error| {
            div()
                .id("chat-worktree-error")
                .test_support()
                .aria_label(error.clone())
                .text_color(theme.danger)
                .child(error)
        });
        let strip = v_flex()
            .id("chat-worktree")
            .test_support()
            .flex_none()
            .gap_1()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .text_caption()
            .child(row)
            .children(error);
        Some(strip.into_any_element())
    }
}

/// What closing a tab leaves of the folder it worked in.
enum Left {
    /// The branch that holds the worktree's work.
    Work(String),
    /// The worktree, which had none, is gone.
    Gone(Worktree),
    /// It worked in no worktree of Vortex's.
    Nothing,
}

/// Removes the worktree `folder` lies in when it holds no work.
fn drop_unused(folder: &Path) -> anyhow::Result<Left> {
    let Some(worktree) = vortex_git::worktree_of(folder)? else {
        return Ok(Left::Nothing);
    };
    let dropped = vortex_git::remove_unused_worktree(&worktree)?;
    Ok(if dropped {
        Left::Gone(worktree)
    } else {
        Left::Work(worktree.branch)
    })
}
