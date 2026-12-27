//! Changed pictures in the diff: how each was and how it is, side by side
//! or, where that is too narrow, one under the other.

use std::collections::HashMap;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, ImageSource, ObjectFit, SharedString, Task, TestSupportExt, checkerboard,
    component::{
        ActiveTheme as _,
        diff::{Diff, DiffAnnotation, DiffFile},
        h_flex, v_flex,
    },
    div, img, px,
};
use vortex_chat::scale::ScaledText as _;
use vortex_git::Versions;

use super::{GitPage, Whole};
use crate::still::{Still, format_of};

/// A commit that adds more shows the others by name.
const MOST: usize = 24;
/// The least width of one, and the most of its height.
const WIDTH: f32 = 160.;
const HEIGHT: f32 = 320.;
const CHECKS: f32 = 8.;

type Pair = [Option<Still>; 2];

#[derive(Default)]
pub(super) struct Pictures {
    /// By the file's path in the diff, once read.
    pairs: HashMap<SharedString, Pair>,
    load: Option<Task<()>>,
}

/// Whether `file` is drawn: git says no more of it than that it changed.
pub(super) fn is_picture(file: &DiffFile) -> bool {
    file.is_binary() && format_of(file.path().as_str().as_ref()).is_some()
}

impl GitPage {
    /// Reads the pictures among the files the diff shows.
    pub(super) fn read_pictures(&mut self, cx: &mut Context<Self>) {
        self.drop_pictures(cx);
        let Some(status) = self.repo.read(cx).status() else {
            return;
        };
        let files = self.diff.read(cx).files().iter();
        let files: Vec<DiffFile> = files
            .filter(|it| is_picture(it))
            .take(MOST)
            .cloned()
            .collect();
        if files.is_empty() {
            return;
        }
        let root = status.root.clone();
        let change = self.selected.clone();
        let commit = match &self.whole {
            Some(Whole::Commit(id)) => Some(id.clone()),
            _ => None,
        };
        let renderer = cx.svg_renderer();
        let read = cx.background_spawn(async move {
            let versions = |file: &DiffFile| -> Versions {
                let paths = [file.original_path(), file.modified_path()];
                let paths = paths.map(|path| path.map(SharedString::as_str));
                match (&change, &commit) {
                    (Some(change), _) => vortex_git::versions(&root, change),
                    (None, Some(id)) => vortex_git::versions_in(&root, id, paths),
                    (None, None) => [None, None],
                }
            };
            let pair = |file: &DiffFile| {
                let format = format_of(file.path().as_str().as_ref());
                versions(file).map(|bytes| Still::read(format?, bytes?, renderer.clone()))
            };
            let pairs = files.iter().map(|file| (file.path().clone(), pair(file)));
            pairs.collect::<HashMap<_, _>>()
        });
        self.pictures.load = Some(cx.spawn(async move |this, cx| {
            let pairs = read.await;
            let _ = this.update(cx, |this, cx| {
                this.pictures.pairs = pairs;
                cx.notify();
            });
        }));
    }

    pub(super) fn drop_pictures(&mut self, cx: &mut App) {
        self.pictures.load = None;
        let pairs = std::mem::take(&mut self.pictures.pairs);
        for still in pairs.into_values().flatten().flatten() {
            still.drop_drawn(cx);
        }
    }

    /// The picture of the one file the diff is of.
    pub(super) fn render_picture(&self, file: &DiffFile, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("git-picture")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .p_3()
            .children(self.pictures.pairs.get(file.path()).map(|it| pair(it, cx)))
    }

    /// `diff` with each picture under its file's name.
    pub(super) fn with_pictures(&self, diff: Diff, cx: &Context<Self>) -> Diff {
        let shown = self.pictures.pairs.keys();
        let shown = shown.map(|path| DiffAnnotation::file(path.clone(), path.clone()));
        let view = cx.entity();
        diff.annotations(shown).render_annotation(move |it, _, cx| {
            let pictures = &view.read(cx).pictures.pairs;
            div().children(pictures.get(it.path()).map(|it| pair(it, cx)))
        })
    }
}

fn pair(pair: &Pair, cx: &App) -> impl IntoElement + use<> {
    let names = match pair {
        [Some(_), None] => ["Deleted", ""],
        [None, Some(_)] => ["", "New"],
        _ => ["Before", "After"],
    };
    let none = pair.iter().all(Option::is_none);
    let theme = cx.theme();
    let one = |(still, name): (&Option<Still>, &'static str)| {
        let still = still.as_ref()?;
        let facts = SharedString::from(format!("{name}: {}", still.facts));
        let image = ImageSource::Render(still.image.clone());
        let (width, height) = (still.size.width, still.size.height);
        Some(
            v_flex()
                .id(SharedString::from(format!("git-picture-{name}")))
                .test_support()
                .aria_label(facts.clone())
                .flex_1()
                .min_w(px(WIDTH))
                .gap_1()
                .child(
                    div()
                        .max_w(px(width))
                        .h(px(height.min(HEIGHT)))
                        .border_1()
                        .border_color(theme.border)
                        .bg(checkerboard(theme.border.opacity(0.5), CHECKS))
                        .child(img(image).size_full().object_fit(ObjectFit::Contain)),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(facts),
                ),
        )
    };
    h_flex()
        .flex_wrap()
        .items_start()
        .gap_3()
        .children(pair.iter().zip(names).filter_map(one))
        .when(none, |it| it.child("This picture cannot be shown."))
}
