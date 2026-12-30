//! Staging changes and committing them by hand: a button on each change and
//! section, and the message box over the list. The commit runs the user's
//! own `git`, so their hooks and identity apply. The message is held to the
//! settings' rules first, as an agent's would be.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, SharedString, Subscription, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Disableable as _, IconName,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{InputEvent, Textarea, TextareaState},
        v_flex,
    },
    div, rems,
};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};
use vortex_git::{Area, Change};

use super::{GitPage, discarding::can_discard, resolving};
use crate::repo_status::RepoStatus;

const PLACEHOLDER: &str = if cfg!(target_os = "macos") {
    "Message (⌘Enter to commit)"
} else {
    "Message (Ctrl+Enter to commit)"
};
const MESSAGE_ROWS: (usize, usize) = (2, 8);
const ERROR_HEIGHT_REMS: f32 = 5.;
/// Rows show their stage button while hovered.
pub(super) const ROW_GROUP: &str = "git-change-row";

pub(super) fn new_message(window: &mut Window, cx: &mut Context<GitPage>) -> Entity<TextareaState> {
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(MESSAGE_ROWS.0, MESSAGE_ROWS.1)
            .placeholder(PLACEHOLDER)
    })
}

pub(super) fn follow_message(
    message: &Entity<TextareaState>,
    window: &mut Window,
    cx: &mut Context<GitPage>,
) -> Subscription {
    cx.subscribe_in(message, window, |this, _, event, window, cx| match event {
        InputEvent::PressEnter {
            secondary: true, ..
        } => this.commit(window, cx),
        InputEvent::Change => cx.notify(),
        _ => {}
    })
}

/// What a write did, once it ends.
pub(super) enum Done {
    Staging,
    /// With the text in the message box as it began, which goes. One typed
    /// meanwhile, as a hook can take long, is for the next commit.
    Committed(SharedString),
    /// A branch was created, so its name box closes.
    Branched,
}

impl GitPage {
    /// Stages `changes`, or unstages staged ones. Staging a file says its
    /// conflicts are resolved, so one still marked with them is asked about.
    pub(super) fn stage(
        &mut self,
        changes: Vec<Change>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Self::ask_secrets(&changes, window, cx).is_some() {
            return;
        }
        let root = self.repo.read(cx).status().map(|status| &status.root);
        let marked = root.map(|root| resolving::still_marked(root, &changes));
        match marked.flatten() {
            Some(marked) => Self::ask_resolved(&marked, changes, window, cx),
            None => self.stage_now(changes, window, cx),
        }
    }

    pub(super) fn stage_now(
        &mut self,
        changes: Vec<Change>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stage = changes.iter().any(|change| change.area != Area::Staged);
        self.write(window, cx, Done::Staging, move |root| {
            if stage {
                vortex_git::stage(root, &changes)
            } else {
                vortex_git::unstage(root, &changes)
            }
        });
    }

    pub(super) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_commit(cx) {
            return;
        }
        let commit = self.settings(cx).git.commit;
        let written = self.message.read(cx).value();
        let message = crate::commit_review::message_rules(&commit)
            .and_then(|rules| crate::commit_review::checked(&written, &rules));
        let message = match message {
            Ok(message) => message,
            Err(problems) => {
                self.write_error = Some(problems.into());
                cx.notify();
                return;
            }
        };
        self.write(window, cx, Done::Committed(written), move |root| {
            vortex_git::commit(root, &message).map(drop)
        });
    }

    /// Something is staged, or a merge is resolved, a message written, and no
    /// write is running.
    fn can_commit(&self, cx: &Context<Self>) -> bool {
        let ready = self.repo.read(cx).status().is_some_and(|status| {
            let any = |area| status.changes.iter().any(|change| change.area == area);
            // Resolved as one side had it, a merge has nothing staged.
            let resolved = status.ongoing.is_some() && !any(Area::Conflicted);
            any(Area::Staged) || resolved
        });
        ready && self.write.is_none() && !self.message.read(cx).value().trim().is_empty()
    }

    /// Runs `act` in the repository's top folder, or in the project's while
    /// there is none, off the main thread, one at a time, then reads the
    /// status again.
    pub(super) fn write(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: Done,
        act: impl FnOnce(&std::path::Path) -> anyhow::Result<()> + Send + 'static,
    ) {
        if self.write.is_some() {
            return;
        }
        let repo = self.repo.read(cx);
        let root = repo.status().map_or(repo.project(), |status| &status.root);
        let root = root.to_path_buf();
        let running = cx.background_spawn(async move { act(&root) });
        self.write = Some(cx.spawn_in(window, async move |this, cx| {
            let result = running.await.map_err(|error| reasons(&error));
            let _ = this.update_in(cx, |this, window, cx| this.wrote(result, done, window, cx));
        }));
        cx.notify();
    }

    fn wrote(
        &mut self,
        result: Result<(), String>,
        done: Done,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write = None;
        let ok = result.is_ok();
        self.write_error = result.err().map(SharedString::from);
        match done {
            Done::Committed(written) if ok => self.take_out(&written, window, cx),
            Done::Branched if ok => self.new_branch = None,
            _ => {}
        }
        self.repo.update(cx, RepoStatus::refresh);
        cx.notify();
    }

    pub(super) fn render_commit_box(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let can_commit = self.can_commit(cx);
        v_flex()
            .id("git-commit-box")
            .test_support()
            .flex_none()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(Textarea::new(&self.message).aria_label("Commit message"))
            .children(self.render_unsaved(cx))
            .child(
                Button::new("git-commit")
                    .primary()
                    .control()
                    .w_full()
                    .label("Commit")
                    .loading(self.write.is_some())
                    .disabled(!can_commit)
                    .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
            )
            .children(self.render_write_error(cx))
    }

    /// Why the last write failed. git can go on for a screenful, so it
    /// scrolls in a few lines and leaves the list its room.
    pub(super) fn render_write_error(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let error = self.write_error.clone()?;
        Some(
            h_flex()
                .items_start()
                .gap_1()
                .child(
                    div()
                        .id("git-write-error")
                        .test_support()
                        .aria_label(error.clone())
                        .flex_1()
                        .min_w_0()
                        .max_h(rems(ERROR_HEIGHT_REMS))
                        .overflow_y_scroll()
                        .text_caption()
                        .text_color(cx.theme().danger)
                        .child(error),
                )
                .child(
                    Button::new("git-write-error-close")
                        .ghost()
                        .row_icon(IconName::Close)
                        .tooltip("Dismiss")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.write_error = None;
                            cx.notify();
                        })),
                ),
        )
    }

    /// Discards a change, and stages it or unstages a staged one; seen while
    /// its row is hovered or picked.
    pub(super) fn row_buttons(
        &self,
        id: &str,
        change: &Change,
        selected: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (icon, tip) = stage_look(change.area, false);
        let picked = vec![change.clone()];
        let discard = can_discard(change.area).then(|| {
            let picked = picked.clone();
            Button::new(SharedString::from(format!("git-discard-{id}")))
                .ghost()
                .row_icon(Lucide::Undo2)
                .tooltip("Discard changes…")
                .disabled(self.write.is_some())
                .on_click(cx.listener(move |_, _, window, cx| {
                    cx.stop_propagation();
                    Self::ask_discard(picked.clone(), window, cx);
                }))
        });
        h_flex()
            .flex_none()
            .when(!selected, |this| {
                this.opacity(0.)
                    .group_hover(ROW_GROUP, |style| style.opacity(1.))
            })
            .children(discard)
            .child(
                Button::new(SharedString::from(format!("git-stage-{id}")))
                    .ghost()
                    .row_icon(icon)
                    .tooltip(tip)
                    .disabled(self.write.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.stage(picked.clone(), window, cx);
                    })),
            )
    }

    fn changes_in(&self, area: Area, cx: &Context<Self>) -> Vec<Change> {
        let status = self.repo.read(cx).status();
        let changes = status.map_or(&[][..], |status| &status.changes);
        let in_area = changes.iter().filter(|change| change.area == area);
        in_area.cloned().collect()
    }

    /// Discards every change in `area`, where that can be.
    pub(super) fn discard_all_button(
        &self,
        id: &str,
        area: Area,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let changes = can_discard(area).then(|| self.changes_in(area, cx))?;
        Some(
            Button::new(SharedString::from(format!("git-discard-all-{id}")))
                .ghost()
                .row_icon(Lucide::Undo2)
                .tooltip("Discard all changes…")
                .disabled(self.write.is_some())
                .on_click(cx.listener(move |_, _, window, cx| {
                    cx.stop_propagation();
                    Self::ask_discard(changes.clone(), window, cx);
                })),
        )
    }

    /// Stages, or unstages, every change in `area`.
    pub(super) fn stage_all_button(&self, id: &str, area: Area, cx: &Context<Self>) -> AnyElement {
        let (icon, tip) = stage_look(area, true);
        let changes = self.changes_in(area, cx);
        Button::new(SharedString::from(format!("git-stage-all-{id}")))
            .ghost()
            .row_icon(icon)
            .tooltip(tip)
            .disabled(self.write.is_some())
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.stage(changes.clone(), window, cx);
            }))
            .into_any_element()
    }
}

/// What went wrong in a sentence, with what git said under it.
fn reasons(error: &anyhow::Error) -> String {
    let reasons: Vec<String> = error.chain().map(ToString::to_string).collect();
    reasons.join("\n")
}

fn stage_look(area: Area, all: bool) -> (Lucide, &'static str) {
    match (area, all) {
        (Area::Staged, false) => (Lucide::Minus, "Unstage"),
        (Area::Staged, true) => (Lucide::Minus, "Unstage all"),
        (Area::Conflicted, false) => (Lucide::Check, "Mark as resolved"),
        (Area::Conflicted, true) => (Lucide::Check, "Mark all as resolved"),
        (_, false) => (Lucide::Plus, "Stage"),
        (_, true) => (Lucide::Plus, "Stage all"),
    }
}
