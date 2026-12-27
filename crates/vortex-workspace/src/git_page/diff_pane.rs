//! The Git page's right side: the picked change's path and controls over
//! its diff, or why there is no diff.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, SharedString, TestSupportExt,
    assets::IconName as Lucide,
    base::Selectable as _,
    component::{
        ActiveTheme, Disableable as _,
        button::{Button, ButtonVariants as _},
        diff::{Diff, DiffFile, DiffMode},
        h_flex, v_flex,
    },
    div,
};
use vortex_chat::scale::{BAR_HEIGHT, ScaledButton as _, ScaledText as _};
use vortex_git::{Area, Change};

use super::{GitPage, changes::line_counts, pictures::is_picture};
use crate::repo_status::kind_color;

impl GitPage {
    pub(super) fn render_diff(&self, cx: &Context<Self>) -> impl IntoElement {
        let body = match self.note(cx) {
            Some(note) => note_view(note, cx),
            None if self.patch.is_none() => div().into_any_element(),
            None => self.render_files(cx),
        };
        // It else shows over the list.
        let error = (self.list_hidden).then(|| self.render_write_error(cx));
        v_flex()
            .size_full()
            .children(
                self.selected
                    .as_ref()
                    .map(|change| self.toolbar(change, cx)),
            )
            .children(self.commit_bar(cx))
            .children(error.flatten())
            .children(self.render_selected_lines(cx))
            .child(div().flex_1().min_h_0().child(body))
    }

    fn render_files(&self, cx: &Context<Self>) -> AnyElement {
        let files = self.diff.read(cx).files();
        let diff = Diff::new(&self.diff)
            .header_visible(self.picked_commit.is_some())
            .soft_wrap(self.wraps(cx))
            .size_full();
        let diff = match (files, &self.selected) {
            ([file], Some(_)) if is_picture(file) => {
                return self.render_picture(file, cx).into_any_element();
            }
            ([file], Some(_)) => self.with_hunk_buttons(diff, file, cx),
            _ => self.with_pictures(diff, cx),
        };
        div()
            .id("git-diff")
            .test_support()
            .size_full()
            .child(diff)
            .into_any_element()
    }

    fn wraps(&self, cx: &Context<Self>) -> bool {
        let told = || self.settings(cx).editor.soft_wrap;
        self.wraps.unwrap_or_else(told)
    }

    /// What shows in place of a diff.
    fn note(&self, cx: &Context<Self>) -> Option<String> {
        if let Err(error) = self.patch.as_ref()? {
            return Some(error.clone());
        }
        match self.diff.read(cx).files() {
            [] => Some("No lines changed.".to_owned()),
            // Among several, each file says so under its own name.
            [file] if self.selected.is_some() => without_lines(file),
            _ => None,
        }
    }

    fn toolbar(&self, change: &Change, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let counts = self.repo.read(cx).status().and_then(|s| s.counts(change));
        let path = vortex_sys::slashed(&change.path);
        let state = match change.area {
            Area::Staged => format!("{}, staged", change.kind.label()),
            _ => change.kind.label().to_owned(),
        };
        h_flex()
            .id("git-diff-toolbar")
            .test_support()
            .aria_label(SharedString::from(format!("{path}: {state}")))
            .flex_none()
            .flex_wrap()
            .gap_x_2()
            .px_3()
            .min_h(BAR_HEIGHT)
            .py_0p5()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_none()
                    .max_w_full()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(match &change.original {
                        Some(original) => format!("{} → {path}", vortex_sys::slashed(original)),
                        None => path,
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .text_caption()
                    .text_color(kind_color(change.kind, theme))
                    .child(state),
            )
            .children(counts.map(|counts| line_counts(counts, theme)))
            .child(div().flex_1())
            .child(self.wrap_button(cx))
            .child(self.mode_buttons(cx))
            .child(self.step_buttons(cx))
            .child(
                Button::new("git-open-file")
                    .ghost()
                    .control_icon(Lucide::ExternalLink)
                    .tooltip("Open in Files (Enter)")
                    .disabled(
                        self.selected
                            .as_ref()
                            .and_then(|change| self.openable(change, cx))
                            .is_none(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.open_selected(cx))),
            )
    }

    fn wrap_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        Button::new("git-wrap")
            .ghost()
            .control()
            .label("Wrap")
            .tooltip("Wrap long lines")
            .selected(self.wraps(cx))
            .on_click(cx.listener(|this, _, _, cx| {
                this.wraps = Some(!this.wraps(cx));
                cx.notify();
            }))
    }

    fn mode_buttons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shown = self.diff.read(cx).mode();
        let modes = [
            ("git-unified", "Unified", DiffMode::Unified),
            ("git-split", "Split", DiffMode::Split),
        ];
        h_flex()
            .flex_none()
            .children(modes.map(|(id, label, mode)| {
                let diff = self.diff.clone();
                Button::new(id)
                    .ghost()
                    .control()
                    .label(label)
                    .selected(shown == mode)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        diff.update(cx, |diff, cx| diff.set_mode(mode, cx));
                        cx.notify();
                    }))
            }))
    }

    /// `2 of 7`, with the way to the changes before and after.
    fn step_buttons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let changes = self.reachable(cx);
        let at = self.position(&changes);
        let place = at.map(|at| format!("{} of {}", at + 1, changes.len()));
        let step = |id, icon, tooltip, forward| {
            Button::new(id)
                .ghost()
                .control_icon(icon)
                .tooltip(tooltip)
                .on_click(cx.listener(move |this, _, _, cx| this.step(forward, cx)))
        };
        let first = at == Some(0) || changes.is_empty();
        let last = at.is_some_and(|at| at + 1 == changes.len()) || changes.is_empty();
        h_flex()
            .flex_none()
            .gap_1()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .children(place)
            .child(
                step(
                    "git-previous",
                    Lucide::ChevronUp,
                    "Previous change (↑)",
                    false,
                )
                .disabled(first),
            )
            .child(step("git-next", Lucide::ChevronDown, "Next change (↓)", true).disabled(last))
    }
}

/// What is said of a change without lines; `None` for one that has them, or
/// a picture, which is drawn.
fn without_lines(file: &DiffFile) -> Option<String> {
    if file.additions() + file.deletions() > 0 || is_picture(file) {
        return None;
    }
    let headers = file.extended_headers();
    let has = |line: &str| headers.iter().any(|header| header.starts_with(line));
    let moved = [file.original_path(), file.modified_path()];
    let said = if file.is_binary() {
        "A binary file, which has no text diff."
    } else if let [Some(from), Some(to)] = moved
        && from != to
    {
        return Some(format!("Renamed from {from}. Nothing else changed."));
    } else if has("new mode 100755") {
        "The file can now be run as a program. Nothing else changed."
    } else if has("new mode 100644") {
        "The file can no longer be run as a program. Nothing else changed."
    } else if moved.contains(&None) {
        "An empty file."
    } else {
        "No lines changed."
    };
    Some(said.to_owned())
}

fn note_view(note: String, cx: &Context<GitPage>) -> AnyElement {
    v_flex()
        .id("git-note")
        .test_support()
        .aria_label(SharedString::from(note.clone()))
        .size_full()
        .p_4()
        .items_center()
        .justify_center()
        .text_center()
        .text_color(cx.theme().muted_foreground)
        .child(note)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_without_lines_is_told_in_words() {
        let said = |headers: &str| {
            let patch = format!("diff --git a/a b/b\n{headers}");
            let files = DiffFile::parse(&patch).expect("a patch");
            without_lines(&files[0])
        };
        let renamed = said("similarity index 100%\nrename from a\nrename to b\n");
        let renamed = renamed.expect("no lines");
        assert_eq!(renamed, "Renamed from a. Nothing else changed.");
        let lines = "--- a/a\n+++ b/b\n@@ -1 +1 @@\n-one\n+two\n";
        assert_eq!(said(lines), None);
    }
}
