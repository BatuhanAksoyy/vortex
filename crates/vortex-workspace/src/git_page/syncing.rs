//! The branch and its remote: how many commits wait on either side, and the
//! one button that evens them out. A push to a protected branch asks first.

use std::{
    path::Path,
    time::{Duration, Instant, SystemTime},
};

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, SharedString, TestSupportExt, Window,
    component::{
        ActiveTheme, Disableable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::TextareaState,
    },
    div,
};
use vortex_chat::{
    alert::{self, Choice},
    scale::{ScaledButton as _, ScaledText as _},
};
use vortex_git::{Asked, Branch, Ongoing, Status};
use vortex_settings::PushPolicy;

use super::{GitPage, committing::Done};
use crate::{pushing, repo_status::RepoStatus};

/// How often the remote is read by itself, with that setting on.
const FETCH_EVERY: Duration = Duration::from_secs(300);

/// What the page shows of the repository besides its status.
#[derive(Default, PartialEq, Eq)]
pub(super) struct About {
    pub branches: Vec<Branch>,
    pub has_remote: bool,
    /// When the remote was last read.
    pub fetched: Option<SystemTime>,
}

/// The commits on either side of a branch and its remote, and what evens
/// them out.
struct Sync {
    said: String,
    label: &'static str,
    id: &'static str,
    pull: bool,
    push: bool,
}

impl GitPage {
    pub(super) fn read_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = self.repo.read(cx).status() else {
            return;
        };
        let root = status.root.clone();
        let ends_in_commit = status.ongoing.is_some_and(|it| !it.goes_on_by_itself());
        let read = cx.background_spawn(async move {
            let about = About {
                branches: vortex_git::branches(&root).unwrap_or_default(),
                has_remote: vortex_git::has_remote(&root),
                fetched: vortex_git::last_fetch(&root),
            };
            let message = ends_in_commit.then(|| vortex_git::prepared_message(&root));
            (about, message.flatten())
        });
        self.about_load = Some(cx.spawn_in(window, async move |this, cx| {
            let (about, message) = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.know(about, message, window, cx);
            });
        }));
    }

    fn know(
        &mut self,
        about: About,
        message: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.about != about {
            self.about = about;
            cx.notify();
        }
        if let Some(message) = message {
            offer(&self.message, message, window, cx);
        }
    }

    pub(super) fn fetch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write(window, cx, Done::Staging, |root| {
            vortex_git::fetch(root, Asked::ByUser)
        });
    }

    /// Reads the remote when the settings ask for that and it is time to.
    /// What goes wrong is not told: nobody waits for it.
    pub fn fetch_in_time(&mut self, cx: &mut Context<Self>) {
        let due = self.fetching.as_ref();
        let due = due.is_none_or(|(last, _)| last.elapsed() >= FETCH_EVERY);
        if !due || !self.about.has_remote || !self.settings(cx).git.auto_fetch {
            return;
        }
        let Some(status) = self.repo.read(cx).status() else {
            return;
        };
        let root = status.root.clone();
        let read = cx.background_spawn(async move {
            let read = vortex_git::fetch(&root, Asked::ByItself);
            if let Err(error) = &read {
                log::info!("cannot fetch: {error:#}");
            }
            read.is_ok()
        });
        let repo = self.repo.downgrade();
        let task = cx.spawn(async move |_, cx| {
            if read.await {
                let _ = repo.update(cx, RepoStatus::refresh);
            }
        });
        self.fetching = Some((Instant::now(), task));
    }

    /// `None` while there is nothing to do: no branch, no remote, or both
    /// sides the same.
    fn sync(&self, status: &Status, cx: &Context<Self>) -> Option<Sync> {
        let branch = status.branch.as_deref()?;
        if status.ongoing.is_some() || !self.about.has_remote {
            return None;
        }
        let settings = self.settings(cx).git.push;
        let pushes = settings.policy != PushPolicy::Never;
        if status.upstream.is_none() {
            return pushes.then(|| Sync {
                said: format!("{branch} is not on {} yet.", settings.remote),
                label: "Push",
                id: "git-push",
                pull: false,
                push: true,
            });
        }
        let (behind, ahead) = (commits(status.behind), commits(status.ahead));
        let (pull, push) = (status.behind > 0, status.ahead > 0);
        let (said, label, id) = match (pull, push) {
            (false, false) => return None,
            (true, false) => (format!("{behind} to pull"), "Pull", "git-pull"),
            (false, true) => (format!("{ahead} to push"), "Push", "git-push"),
            (true, true) => (
                format!("{behind} to pull, {} to push", status.ahead),
                if pushes { "Pull, Then Push" } else { "Pull" },
                "git-sync",
            ),
        };
        Some(Sync {
            said,
            label,
            id,
            pull,
            push: push && pushes,
        })
    }

    pub(super) fn render_sync(
        &self,
        status: &Status,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let Sync {
            said,
            label,
            id,
            pull,
            push,
        } = self.sync(status, cx)?;
        let said = SharedString::from(said);
        let button = (pull || push).then(|| {
            Button::new(id)
                .control()
                .label(label)
                .loading(self.write.is_some())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask_sync(pull, push, window, cx);
                }))
        });
        Some(
            h_flex()
                .gap_2()
                .child(
                    div()
                        .id("git-distance")
                        .test_support()
                        .aria_label(said.clone())
                        .flex_1()
                        .min_w_0()
                        .text_caption()
                        .child(said),
                )
                .children(button),
        )
    }

    fn ask_sync(&mut self, pull: bool, push: bool, window: &mut Window, cx: &mut Context<Self>) {
        let branch = self.repo.read(cx).status();
        let Some(branch) = branch.and_then(|status| status.branch.clone()) else {
            return;
        };
        if !push || !pushing::is_protected(&branch, &self.settings(cx).git.push) {
            self.even_out(pull, push, window, cx);
            return;
        }
        let view = cx.entity().downgrade();
        let title = format!("Push to {branch}?");
        let mut description = format!(
            "{branch} is a protected branch. Pushing sends its new commits to everyone \
             who works on it."
        );
        if pull {
            description.push_str(" The commits you do not have are pulled first.");
        }
        let push = Choice::new("ok", "Push", move |window, cx| {
            let _ = view.update(cx, |this, cx| this.even_out(pull, true, window, cx));
        });
        let choices = vec![Choice::cancel("cancel"), push.main()];
        alert::ask(title, description, choices, window, cx);
    }

    fn even_out(&mut self, pull: bool, push: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = self.repo.read(cx).status() else {
            return;
        };
        let Some(branch) = status.branch.clone() else {
            return;
        };
        let upstream = status.upstream.clone();
        let remote = self.settings(cx).git.push.remote;
        self.write(window, cx, Done::Staging, move |root| {
            if pull {
                vortex_git::pull(root, &branch)?;
            }
            if push {
                vortex_git::push(root, &branch, upstream.as_deref(), &remote)?;
            }
            Ok(())
        });
    }

    /// What git stopped in the middle of, with the ways on.
    pub(super) fn render_ongoing(
        &self,
        status: &Status,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let ongoing = status.ongoing?;
        let clashes = (status.changes.iter()).any(|it| it.area == vortex_git::Area::Conflicted);
        let (doing, name) = names(ongoing);
        let next = match (clashes, ongoing.goes_on_by_itself()) {
            (true, _) => "Resolve the conflicts and stage the files.",
            (false, true) => "Continue once everything is staged.",
            (false, false) => "Commit to finish it.",
        };
        let said = SharedString::from(format!("{doing}. {next}"));
        let go_on = ongoing.goes_on_by_itself().then(|| {
            Button::new("git-continue")
                .primary()
                .control()
                .label("Continue")
                .disabled(clashes || self.write.is_some())
                .on_click(cx.listener(move |this, _, window, cx| {
                    let go_on = move |root: &Path| vortex_git::go_on(root, ongoing);
                    this.write(window, cx, Done::Staging, go_on);
                }))
        });
        let abort = Button::new("git-abort")
            .control()
            .label("Abort")
            .disabled(self.write.is_some())
            .on_click(cx.listener(move |_, _, window, cx| {
                let view = cx.entity().downgrade();
                let abort = move |root: &Path| vortex_git::abort(root, ongoing);
                let abort = Choice::new("ok", "Abort", move |window, cx| {
                    let _ =
                        view.update(cx, |this, cx| this.write(window, cx, Done::Staging, abort));
                });
                alert::ask(
                    format!("Abort the {name}?"),
                    "The files go back to how they were before it. What you resolved is lost.",
                    vec![Choice::cancel("cancel"), abort.main().danger()],
                    window,
                    cx,
                );
            }));
        Some(
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .id("git-ongoing")
                        .test_support()
                        .aria_label(said.clone())
                        .flex_1()
                        .min_w_40()
                        .text_caption()
                        .text_color(cx.theme().warning)
                        .child(said),
                )
                .children(go_on)
                .child(abort),
        )
    }
}

/// Puts git's own message for a merge in the box, unless the user wrote one.
fn offer(
    message: &Entity<TextareaState>,
    text: String,
    window: &mut Window,
    cx: &mut Context<GitPage>,
) {
    if message.read(cx).value().trim().is_empty() {
        message.update(cx, |message, cx| message.set_value(text, window, cx));
    }
}

fn commits(count: usize) -> String {
    match count {
        1 => "1 commit".to_owned(),
        count => format!("{count} commits"),
    }
}

const fn names(ongoing: Ongoing) -> (&'static str, &'static str) {
    match ongoing {
        Ongoing::Merge => ("Merging", "merge"),
        Ongoing::Rebase => ("Rebasing", "rebase"),
        Ongoing::CherryPick => ("Cherry-picking", "cherry-pick"),
        Ongoing::Revert => ("Reverting", "revert"),
    }
}
