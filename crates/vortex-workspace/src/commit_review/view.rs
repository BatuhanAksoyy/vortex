//! What the card shows: the files it takes, the message and the way out.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, FontWeight, SharedString, TestSupportExt, Window,
    component::{
        ActiveTheme, Disableable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        h_flex,
        input::{Input, Textarea},
        v_flex,
    },
    div, px,
};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};

use super::CommitReview;

const WIDTH: f32 = 420.;
const FILES_HEIGHT: f32 = 160.;

impl Render for CommitReview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let title = self.title();
        let stays = self.stays().map(|note| {
            div()
                .id("commit-review-stays")
                .test_support()
                .aria_label(note.clone())
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(note)
        });
        v_flex()
            .id("commit-review")
            .test_support()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .w(px(WIDTH))
            .max_w_full()
            .gap_3()
            .p_4()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .shadow_lg()
            .child(
                div()
                    .id("commit-review-title")
                    .test_support()
                    .aria_label(SharedString::from(title.clone()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .children(stays)
            .child(self.render_files(cx))
            .children(self.render_unsaved(cx))
            .child(Textarea::new(&self.message).aria_label("Commit message"))
            .child(Input::new(&self.note).aria_label("Note for the agent"))
            .children(self.error.clone().map(|error| {
                div()
                    .id("commit-review-error")
                    .test_support()
                    .aria_label(error.clone())
                    .text_caption()
                    .text_color(theme.danger)
                    .child(error)
            }))
            .child(self.render_buttons(cx))
    }
}

impl CommitReview {
    /// How many files the commit takes.
    pub(super) fn taken(&self) -> usize {
        self.files.iter().filter(|file| file.taken).count()
    }

    /// Whether committing pushes the branch as well.
    pub(super) fn pushes(&self) -> bool {
        let push = self.push.as_ref().zip(self.branch.as_deref());
        push.is_some_and(|(push, branch)| !crate::pushing::is_protected(branch, push))
    }

    pub(super) fn commit_word(&self) -> &'static str {
        if self.pushes() {
            "Commit and Push"
        } else {
            "Commit"
        }
    }

    /// What committing does: `Commit 2 files to work and push?`.
    pub(super) fn title(&self) -> String {
        let files = match self.taken() {
            1 => "1 file".to_owned(),
            count => format!("{count} files"),
        };
        let to = self.branch.as_ref().map(|branch| format!(" to {branch}"));
        let push = if self.pushes() { " and push" } else { "" };
        format!("Commit {files}{}{push}?", to.unwrap_or_default())
    }

    /// Says so when the settings ask for a push that is not made.
    pub(super) fn stays(&self) -> Option<SharedString> {
        let branch = self.branch.as_ref()?;
        let held = self.push.is_some() && !self.pushes();
        held.then(|| {
            format!("{branch} is protected, so it is pushed only from the Git page.").into()
        })
    }

    fn render_files(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let rows = self.files.iter().enumerate().map(|(at, file)| {
            let session = file.session.as_ref();
            let session = session.map(|name| format!("Changed in: {name}"));
            h_flex()
                .gap_2()
                .text_caption()
                .child(
                    Checkbox::new(("commit-review-file", at))
                        .aria_label(file.path.clone())
                        .checked(file.taken)
                        .on_click(cx.listener(move |this, taken: &bool, _, cx| {
                            this.files[at].taken = *taken;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex_none()
                        .w_4()
                        .text_color(theme.muted_foreground)
                        .child(file.letter.to_string()),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(file.path.clone()))
                        .children(session.map(|session| {
                            div()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(session)
                        })),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(theme.success)
                        .child(format!("+{}", file.added)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(theme.danger)
                        .child(format!("−{}", file.removed)),
                )
        });
        v_flex()
            .id("commit-review-files")
            .test_support()
            .max_h(px(FILES_HEIGHT))
            .overflow_y_scroll()
            .gap_0p5()
            .children(rows)
    }

    /// Names what is typed in the project's files and not on disk, which the
    /// commit would leave out.
    fn render_unsaved(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let project = self.editing.clone()?;
        let unsaved = project.read(cx).unsaved(cx);
        let said = match unsaved.as_slice() {
            [] => return None,
            [one] => format!("{} has changes that are not saved.", one.read(cx).title()),
            more => format!("{} files have changes that are not saved.", more.len()),
        };
        let said = SharedString::from(said);
        Some(
            h_flex()
                .gap_2()
                .child(
                    div()
                        .id("commit-review-unsaved")
                        .test_support()
                        .aria_label(said.clone())
                        .flex_1()
                        .text_caption()
                        .text_color(cx.theme().warning)
                        .child(said),
                )
                .child(
                    Button::new("commit-review-save")
                        .ghost()
                        .control()
                        .label("Save")
                        .on_click(move |_, window, cx| {
                            project.update(cx, |project, cx| project.save_all(window, cx));
                        }),
                ),
        )
    }

    fn render_buttons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("commit-review-reject")
                    .control()
                    .label("Reject")
                    .disabled(self.committing.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.reject(cx))),
            )
            .child(
                Button::new("commit-review-commit")
                    .primary()
                    .control()
                    .label(self.commit_word())
                    .disabled(self.taken() == 0)
                    .loading(self.committing.is_some())
                    .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
            )
    }
}
