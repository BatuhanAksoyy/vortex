//! The Git page's history: the latest commits of the branches, under the
//! changes, with the graph of how they join. Picking one shows what it
//! changed.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, FontWeight, SharedString, TestSupportExt,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Icon, h_flex,
        menu::{ContextMenuExt as _, PopupMenuItem},
        v_flex,
    },
    div, px, relative,
};
use vortex_chat::scale::{BAR_HEIGHT, ScaledIcon as _, ScaledText as _};
use vortex_git::{Commit, GraphRow};

use super::{
    GitPage, Whole, commit_card,
    graph_lanes::{self, Palette},
};
use crate::{row_tip, session_list::ago};

/// Enough to look back with; older ones are for `git log`.
const MAX_COMMITS: usize = 200;
/// Past it a branch's name at its commit is cut short.
/// The most of a commit's row its branches take from its subject.
const REFS_MOST: f32 = 0.5;
const REF_MAX_WIDTH: f32 = 96.;

/// What every commit's row is drawn with.
#[derive(Clone, Copy)]
struct Shared {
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
        self.whole = Some(Whole::Commit(id.clone()));
        let read = cx.background_spawn(async move { vortex_git::show(&root, &id) });
        self.diff_load = Some(cx.spawn(async move |this, cx| {
            let patch = read.await;
            let _ = this.update(cx, |this, cx| this.show_diff(patch, cx));
        }));
        cx.notify();
    }

    pub(super) fn picked(&self) -> Option<&Commit> {
        let Some(Whole::Commit(id)) = &self.whole else {
            return None;
        };
        self.commits.iter().find(|commit| commit.id == *id)
    }

    pub(super) fn render_history(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let shared = Shared {
            palette: Palette::of(cx),
            now: SystemTime::now(),
        };
        let rows: Vec<AnyElement> = (self.commits.iter().zip(&self.graph))
            .map(|(commit, row)| self.commit_row(commit, row, shared, cx))
            .collect();
        v_flex()
            .id("git-history")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .border_t_1()
            .border_color(theme.border)
            .child(self.history_heading(cx))
            .when(!self.history_folded, |side| {
                side.child(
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
            })
    }

    /// Folds the list away and back.
    fn history_heading(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        h_flex()
            .id("git-history-heading")
            .test_support()
            .flex_none()
            .gap_1p5()
            .px_2()
            .py_1p5()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.history_folded ^= true;
                cx.notify();
            }))
            .child(
                Icon::new(if self.history_folded {
                    Lucide::ChevronRight
                } else {
                    Lucide::ChevronDown
                })
                .in_row()
                .text_color(theme.muted_foreground),
            )
            .child("History")
    }

    fn commit_row(
        &self,
        commit: &Commit,
        row: &GraphRow,
        shared: Shared,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let picked = matches!(&self.whole, Some(Whole::Commit(id)) if *id == commit.id);
        let id = commit.id.clone();
        let hover = theme.list_hover;
        let (repo, tip_commit) = (self.repo.clone(), commit.clone());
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
            .map(|row| {
                row_tip::beside_menu(row, move |window, cx| {
                    commit_card::tooltip(&tip_commit, &repo, window, cx)
                })
            })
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
                graph_lanes::width(row),
                shared.palette,
            ))
            .child(commit_text(commit, shared.now, cx))
            .context_menu(move |menu, _, _| {
                menu.item(copy_item("Copy hash", &hash))
                    .item(copy_item("Copy message", &message))
            })
            .into_any_element()
    }

    /// Over the diff of a picked commit or a turn: what it is.
    pub(super) fn commit_bar(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (title, about) = if matches!(self.whole, Some(Whole::Turn)) {
            ("What the turn changed".to_owned(), None)
        } else {
            let commit = self.picked()?;
            let when = ago(commit.time, SystemTime::now());
            let about = format!("{} · {} · {when}", commit.short_id(), commit.author);
            (commit.subject.clone(), Some(about))
        };
        let theme = cx.theme();
        Some(
            h_flex()
                .id("git-commit-bar")
                .test_support()
                .flex_none()
                .gap_2()
                .px_3()
                .h(BAR_HEIGHT)
                .border_b_1()
                .border_color(theme.border)
                .text_sm()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(div().flex_1())
                .children(about.map(|about| {
                    div()
                        .flex_none()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(about)
                })),
        )
    }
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

/// The commit's subject, and the branches at it in the room that leaves,
/// over who made it and when.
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
                .child(
                    div()
                        .id("git-commit-subject")
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .truncate()
                        .child(commit.subject.clone()),
                )
                .child(
                    // What does not fit is on the row's card.
                    h_flex()
                        .flex_none()
                        .max_w(relative(REFS_MOST))
                        .gap_1()
                        .overflow_hidden()
                        .children(commit.refs.iter().map(|name| ref_badge(name, cx))),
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

/// A branch or tag at a commit.
pub(super) fn ref_badge(name: &str, cx: &App) -> impl IntoElement + use<> {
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
