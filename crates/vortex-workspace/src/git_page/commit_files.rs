//! The files a picked commit changed, listed over its diff.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, TestSupportExt,
    component::{
        ActiveTheme,
        diff::{DiffFile, DiffFileStatus, DiffLinePosition, DiffSide},
        h_flex, v_flex,
    },
    div, px,
};

use vortex_chat::scale::ScaledText as _;

use super::GitPage;

/// How tall the list of a commit's files grows before it scrolls.
const FILES_MAX_HEIGHT: f32 = 140.;

impl GitPage {
    /// Over the diff of a picked commit: the files it changed, each of which
    /// takes the diff to it. A commit of one file has nothing to choose from.
    pub(super) fn commit_files(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        self.picked()?;
        let files = self.diff.read(cx).files();
        if files.len() < 2 {
            return None;
        }
        let theme = cx.theme();
        let rows: Vec<AnyElement> = files.iter().map(|file| file_row(file, cx)).collect();
        Some(
            v_flex()
                .id("git-commit-files")
                .test_support()
                .flex_none()
                .max_h(px(FILES_MAX_HEIGHT))
                .overflow_y_scroll()
                .border_b_1()
                .border_color(theme.border)
                .children(rows),
        )
    }
}

fn file_row(file: &DiffFile, cx: &Context<GitPage>) -> AnyElement {
    let theme = cx.theme();
    let path = file.path().clone();
    let (letter, color) = match file.status() {
        DiffFileStatus::Added => ("A", theme.success),
        DiffFileStatus::Deleted => ("D", theme.danger),
        DiffFileStatus::Renamed => ("R", theme.info),
        DiffFileStatus::Copied => ("C", theme.info),
        _ => ("M", theme.warning),
    };
    let side = if file.status() == DiffFileStatus::Deleted {
        DiffSide::Original
    } else {
        DiffSide::Modified
    };
    let hover = theme.list_hover;
    let go = path.clone();
    h_flex()
        .id(SharedString::from(format!("git-commit-file-{path}")))
        .test_support()
        .gap_2()
        .px_3()
        .py_0p5()
        .text_sm()
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(cx.listener(move |this, _, _, cx| {
            let position = DiffLinePosition::new(go.clone(), side, 1);
            this.diff
                .update(cx, |diff, cx| diff.scroll_to_line(position, cx));
        }))
        .child(div().w_4().flex_none().text_color(color).child(letter))
        .child(div().min_w_0().flex_1().truncate().child(path))
        .child(
            div()
                .flex_none()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(format!("+{} −{}", file.additions(), file.deletions())),
        )
        .into_any_element()
}
