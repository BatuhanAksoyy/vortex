//! The Git page's history: the latest commits of the branches, under the
//! changes, with the graph of how they join. Picking one shows what it
//! changed.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, FontWeight, Pixels, SharedString, TestSupportExt,
    component::{
        ActiveTheme,
        diff::{DiffFile, DiffFileStatus, DiffLinePosition, DiffSide},
        h_flex,
        menu::{ContextMenuExt as _, PopupMenuItem},
        tooltip::Tooltip,
        v_flex,
    },
    div, px,
};
use vortex_chat::scale::ScaledText as _;
use vortex_git::{Commit, GraphRow};

use super::{
    GitPage,
    graph_lanes::{self, Palette},
};
use crate::session_list::ago;

/// Enough to look back with; older ones are for `git log`.
const MAX_COMMITS: usize = 200;
/// Past it a branch's name at its commit is cut short.
const REF_MAX_WIDTH: f32 = 96.;

/// What every commit's row is drawn with.
#[derive(Clone, Copy)]
struct Shared {
    /// The graph's, beside each row.
    width: Pixels,
    palette: Palette,
    now: SystemTime,
}

impl GitPage {
    /// Reads the commits again; the page changes only if they did.
    pub(super) fn read_log(&mut self, cx: &mut Context<Self>) {
        let root = self
            .repo
            .read(cx)
            .status()
            .map(|status| status.root.clone());
        let Some(root) = root else {
            return;
        };
        let read = cx.background_spawn(async move { vortex_git::log(&root, MAX_COMMITS) });
        self.log_load = Some(cx.spawn(async move |this, cx| {
            let Ok(commits) = read.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| this.show_commits(commits, cx));
        }));
    }

    fn show_commits(&mut self, commits: Vec<Commit>, cx: &mut Context<Self>) {
        if self.commits != commits {
            self.graph = vortex_git::graph(&commits);
            self.commits = commits;
            cx.notify();
        }
    }

    pub(super) fn pick_commit(&mut self, id: String, cx: &mut Context<Self>) {
        let root = self
            .repo
            .read(cx)
            .status()
            .map(|status| status.root.clone());
        let Some(root) = root else {
            return;
        };
        self.selected = None;
        self.patch = None;
        self.picked_commit = Some(id.clone());
        let read = cx.background_spawn(async move { vortex_git::show(&root, &id) });
        self.diff_load = Some(cx.spawn(async move |this, cx| {
            let patch = read.await;
            let _ = this.update(cx, |this, cx| this.show_diff(patch, cx));
        }));
        cx.notify();
    }

    pub(super) fn picked(&self) -> Option<&Commit> {
        let id = self.picked_commit.as_ref()?;
        self.commits.iter().find(|commit| commit.id == *id)
    }

    pub(super) fn render_history(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let shared = Shared {
            width: graph_lanes::width(&self.graph),
            palette: Palette::of(cx),
            now: SystemTime::now(),
        };
        let rows: Vec<AnyElement> = (self.commits.iter().zip(&self.graph))
            .map(|(commit, row)| self.commit_row(commit, row, shared, cx))
            .collect();
        v_flex()
            .id("git-history")
            .test_support()
            .size_full()
            .border_r_1()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_1p5()
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.secondary)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("History"),
            )
            .child(
                v_flex()
                    .id("git-commits")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(rows.is_empty(), |list| {
                        list.child(
                            div()
                                .p_3()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child("No commits yet."),
                        )
                    })
                    .children(rows),
            )
    }

    fn commit_row(
        &self,
        commit: &Commit,
        row: &GraphRow,
        shared: Shared,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let picked = self.picked_commit.as_ref() == Some(&commit.id);
        let id = commit.id.clone();
        let hover = theme.list_hover;
        let tip = SharedString::from(commit_tip(commit, shared.now));
        let (hash, message) = (commit.id.clone(), commit_message(commit));
        // Not an `h_flex`, which centers: the graph stretches to the row's height, so
        // its lines meet those of the rows above and below.
        div()
            .id(SharedString::from(format!("git-commit-{}", commit.id)))
            .test_support()
            .aria_label(SharedString::from(commit.subject.clone()))
            .flex()
            .flex_none()
            .gap_1()
            .pl_1()
            .pr_3()
            .border_l_2()
            .border_color(gpui_kit::transparent_black())
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .when(picked, |row| {
                row.bg(theme.list_active).border_color(theme.primary)
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus(window, cx);
                this.pick_commit(id.clone(), cx);
                this.reveal_diff(cx);
            }))
            .child(graph_lanes::render(
                row.clone(),
                shared.width,
                shared.palette,
            ))
            .child(commit_text(commit, shared.now, cx))
            .context_menu(move |menu, _, _| {
                menu.item(copy_item("Copy Hash", &hash))
                    .item(copy_item("Copy Message", &message))
            })
            .into_any_element()
    }

    /// Over the diff of a picked commit: what it is.
    pub(super) fn commit_bar(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let commit = self.picked()?;
        let theme = cx.theme();
        let when = ago(commit.time, SystemTime::now());
        Some(
            h_flex()
                .id("git-commit-bar")
                .test_support()
                .flex_none()
                .gap_2()
                .px_3()
                .py_1p5()
                .border_b_1()
                .border_color(theme.border)
                .text_sm()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(commit.subject.clone()),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .flex_none()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "{} · {} · {when}",
                            commit.short_id(),
                            commit.author
                        )),
                ),
        )
    }
}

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

/// An item that puts `text` on the clipboard.
fn copy_item(label: &'static str, text: &str) -> PopupMenuItem {
    let text = text.to_owned();
    PopupMenuItem::new(label).on_click(move |_, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
    })
}

/// The commit's message as it was written: the subject, a blank line, the
/// rest.
fn commit_message(commit: &Commit) -> String {
    if commit.body.is_empty() {
        commit.subject.clone()
    } else {
        format!("{}\n\n{}", commit.subject, commit.body)
    }
}

/// What hovering a commit tells: its whole message, then who made it and when.
fn commit_tip(commit: &Commit, now: SystemTime) -> String {
    let message = commit_message(commit);
    format!(
        "{message}\n\n{} · {} · {}",
        commit.short_id(),
        commit.author,
        ago(commit.time, now)
    )
}

/// The commit's branches and subject over who made it and when.
fn commit_text(
    commit: &Commit,
    now: SystemTime,
    cx: &Context<GitPage>,
) -> impl IntoElement + use<> {
    let about = format!(
        "{} · {} · {}",
        commit.short_id(),
        commit.author,
        ago(commit.time, now)
    );
    v_flex()
        .flex_1()
        .min_w_0()
        .py_1()
        .child(
            h_flex()
                .gap_1()
                .min_w_0()
                .children(commit.refs.iter().map(|name| ref_badge(name, cx)))
                .child(
                    div()
                        .min_w_0()
                        .text_sm()
                        .truncate()
                        .child(commit.subject.clone()),
                ),
        )
        .child(
            div()
                .text_caption()
                .truncate()
                .text_color(cx.theme().muted_foreground)
                .child(about),
        )
}

/// A branch or tag at a commit, before its subject.
fn ref_badge(name: &str, cx: &Context<GitPage>) -> impl IntoElement + use<> {
    let theme = cx.theme();
    div()
        .flex_none()
        .max_w(px(REF_MAX_WIDTH))
        .px_1()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .text_caption()
        .text_color(theme.muted_foreground)
        .truncate()
        .child(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(body: &str) -> Commit {
        Commit {
            id: "abcdef1234".to_owned(),
            parents: Vec::new(),
            refs: Vec::new(),
            subject: "Fix it".to_owned(),
            body: body.to_owned(),
            author: "Ada".to_owned(),
            time: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn hovering_a_commit_tells_its_message_and_who_made_it() {
        let now = SystemTime::UNIX_EPOCH;
        let tip = commit_tip(&commit("Because."), now);
        assert!(
            tip.starts_with("Fix it\n\nBecause.\n\nabcdef1 · Ada · "),
            "{tip}"
        );
        let short = commit_tip(&commit(""), now);
        assert!(short.starts_with("Fix it\n\nabcdef1 · Ada"), "{short}");
    }
}
