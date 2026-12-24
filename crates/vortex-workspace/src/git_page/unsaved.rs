//! Files edited and not saved while a commit is made: git takes what is on
//! disk, so what was typed since would be missing from it without a word.

use std::path::PathBuf;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, SharedString, TestSupportExt, Window,
    component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div,
};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};
use vortex_git::{Area, Change, Kind};

use super::{GitPage, unread::listed};
use crate::editor_pane::Document;

/// More names than this are only counted.
const NAMED: usize = 2;

impl GitPage {
    /// The files of the repository edited and not saved, by their paths
    /// from its top.
    pub(super) fn unsaved(&self, cx: &App) -> Vec<(PathBuf, Entity<Document>)> {
        let Some(status) = self.repo.read(cx).status() else {
            return Vec::new();
        };
        let Ok(root) = vortex_sys::canonical(&status.root) else {
            return Vec::new();
        };
        let panes = self.editors.iter();
        panes
            .flat_map(|pane| pane.read(cx).unsaved(cx))
            .filter_map(|document| {
                let path = document.read(cx).path()?;
                let path = vortex_sys::canonical(path).ok()?;
                let relative = path.strip_prefix(&root).ok()?.to_path_buf();
                Some((relative, document))
            })
            .collect()
    }

    /// Says over the Commit button what is not saved, with a way to have it
    /// in the commit.
    pub(super) fn render_unsaved(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let unsaved = self.unsaved(cx);
        let names: Vec<_> = (unsaved.iter())
            .map(|(path, _)| path.file_name().unwrap_or_default().to_string_lossy())
            .collect();
        let said = match names.len() {
            0 => return None,
            1 => format!("{} has changes that are not saved.", names[0]),
            2..=NAMED => format!("{} have changes that are not saved.", listed(&names)),
            count => format!("{count} files have changes that are not saved."),
        };
        let said = SharedString::from(said);
        let theme = cx.theme();
        Some(
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .id("git-unsaved")
                        .test_support()
                        .aria_label(said.clone())
                        .flex_1()
                        .min_w_32()
                        .text_caption()
                        .text_color(theme.warning)
                        .child(said),
                )
                .child(
                    Button::new("git-save-and-stage")
                        .ghost()
                        .control()
                        .label("Save and Stage")
                        .disabled(self.write.is_some())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.save_and_stage(window, cx);
                        })),
                ),
        )
    }

    fn save_and_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut saves = Vec::new();
        for (path, document) in self.unsaved(cx) {
            let save = document.update(cx, |document, cx| document.save(window, cx));
            saves.push((path, save));
        }
        cx.spawn_in(window, async move |this, cx| {
            let mut changes = Vec::new();
            for (path, save) in saves {
                // One that clashes with the disk waits for its answer.
                changes.extend(save.await.then_some(Change {
                    path,
                    original: None,
                    area: Area::Unstaged,
                    kind: Kind::Modified,
                }));
            }
            if changes.is_empty() {
                return;
            }
            let _ = this.update_in(cx, |this, window, cx| this.stage_now(changes, window, cx));
        })
        .detach();
    }
}
