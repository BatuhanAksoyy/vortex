//! The Git page's right side: the picked change's path and controls over
//! its diff, or why there is no diff.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, SharedString, TestSupportExt,
    assets::IconName as Lucide,
    base::Selectable as _,
    component::{
        ActiveTheme, Disableable as _, Theme,
        button::{Button, ButtonVariants as _},
        diff::{Diff, DiffFile, DiffMode},
        h_flex, v_flex,
    },
    div,
};
use vortex_chat::scale::{BAR_HEIGHT, ScaledButton as _, ScaledText as _};
use vortex_git::{Area, Change};

use super::{
    GitPage,
    changes::{self, line_counts},
    pictures::is_picture,
};
use crate::{
    bar_commands::{self, BarCommand},
    one_side::Side,
    repo_status::kind_color,
};

const OPEN: &str = "Open in Files (Enter)";
/// How much sooner a file's folder is cut short than its name.
const FOLDER_YIELD: f32 = 100.;

impl GitPage {
    pub(super) fn render_diff(&self, cx: &Context<Self>) -> impl IntoElement {
        let body = match self.note(cx) {
            Some(note) => note_view(note, cx),
            None if self.patch.is_none() => div().into_any_element(),
            None => self.render_files(cx),
        };
        // It else shows over the list.
        let covered = self.list_hidden || self.fit.sides.alone(cx) == Some(Side::Detail);
        let error = covered.then(|| self.render_write_error(cx));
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
            .header_visible(self.whole.is_some())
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
        let bare = self.fit.is_bare(cx);
        h_flex()
            .id("git-diff-toolbar")
            .test_support()
            .aria_label(SharedString::from(format!("{path}: {state}")))
            .relative()
            .child(self.fit.diff.measure(cx.entity_id()))
            .flex_none()
            .gap_x_2()
            .px_3()
            .h(BAR_HEIGHT)
            .border_b_1()
            .border_color(theme.border)
            .child(file_name(change, &path, cx.theme()))
            .when(!bare, |bar| {
                bar.child(
                    div()
                        .flex_none()
                        .text_caption()
                        .text_color(kind_color(change.kind, theme))
                        .child(state),
                )
                .children(counts.map(|counts| line_counts(counts, theme)))
            })
            .when(self.fit.has_modes(cx), |bar| {
                bar.child(self.wrap_button(cx)).child(self.mode_buttons(cx))
            })
            .child(self.step_buttons(cx))
            .when(!bare, |bar| bar.child(self.open_button(cx)))
            .when(!self.fit.has_modes(cx), |bar| {
                bar.child(bar_commands::more("git-diff-more", self.more_commands(cx)))
            })
    }

    fn open_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        Button::new("git-open-file")
            .ghost()
            .control_icon(Lucide::ExternalLink)
            .tooltip(OPEN)
            .disabled(!self.can_open(cx))
            .on_click(cx.listener(|this, _, _, cx| this.open_selected(cx)))
    }

    fn can_open(&self, cx: &Context<Self>) -> bool {
        let selected = self.selected.as_ref();
        selected.is_some_and(|change| self.openable(change, cx).is_some())
    }

    /// What the bar has no room for.
    fn more_commands(&self, cx: &Context<Self>) -> Vec<BarCommand> {
        let command = |id, icon, label, act: fn(&mut Self, &mut Context<Self>)| {
            let page = cx.entity().downgrade();
            BarCommand::new(id, icon, label, move |_, cx| {
                let _ = page.update(cx, act);
            })
        };
        let open = self.fit.is_bare(cx).then(|| {
            command("git-open-file", Lucide::ExternalLink, OPEN, |this, cx| {
                this.open_selected(cx);
            })
            .disabled(!self.can_open(cx))
        });
        let mode = self.diff.read(cx).mode();
        let others = [
            command(
                "git-wrap",
                Lucide::TextWrap,
                "Wrap long lines",
                Self::toggle_wrap,
            )
            .on(self.wraps(cx)),
            command("git-unified", Lucide::Rows2, "Unified diff", |this, cx| {
                this.pick_diff_mode(DiffMode::Unified, cx);
            })
            .on(mode == DiffMode::Unified),
            command("git-split", Lucide::Columns2, "Split diff", |this, cx| {
                this.pick_diff_mode(DiffMode::Split, cx);
            })
            .on(mode == DiffMode::Split)
            .disabled(!self.fit.can_split(cx)),
        ];
        open.into_iter().chain(others).collect()
    }

    fn toggle_wrap(&mut self, cx: &mut Context<Self>) {
        self.wraps = Some(!self.wraps(cx));
        cx.notify();
    }

    fn wrap_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        Button::new("git-wrap")
            .ghost()
            .control()
            .label("Wrap")
            .tooltip("Wrap long lines")
            .selected(self.wraps(cx))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_wrap(cx)))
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
                Button::new(id)
                    .ghost()
                    .control()
                    .label(label)
                    .selected(shown == mode)
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_diff_mode(mode, cx)))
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
            .children(place.filter(|_| !self.fit.is_bare(cx)))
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

/// The changed file in the bar: its name, then the folder it is in or the
/// name it had, which gives way first.
fn file_name(change: &Change, path: &str, theme: &Theme) -> impl IntoElement + use<> {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    h_flex()
        .id("git-diff-file")
        .flex_1()
        .min_w_0()
        .gap_2()
        .tooltip(changes::tip(change, path))
        .child(
            div()
                .flex_initial()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(name.to_owned()),
        )
        .child(
            div()
                .flex_shrink(FOLDER_YIELD)
                .min_w_0()
                .truncate()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(match &change.original {
                    Some(original) => format!("from {}", vortex_sys::slashed(original)),
                    None => folder.to_owned(),
                }),
        )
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
