//! What hovering a commit shows: its message, who made it and when, the
//! hash, where branches and tags point at it, and how much it changed. The
//! size of the change is read when the card opens, as no row needs it
//! until then.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyView, App, Context, Entity, FontWeight, Render, SharedString, Task, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{ActiveTheme, Icon, h_flex, tooltip::Tooltip, v_flex},
    div, px,
};
use vortex_chat::scale::{ScaledIcon as _, ScaledText as _};
use vortex_git::{Commit, Stat};

use super::history::ref_badge;
use crate::{repo_status::RepoStatus, session_list::ago};

/// How wide the card grows before its lines wrap.
const CARD_WIDTH: f32 = 340.;
/// How tall a long message gets before the rest is cut off.
const MESSAGE_MAX_HEIGHT: f32 = 160.;

pub(super) struct CommitCard {
    commit: Commit,
    now: SystemTime,
    /// `None` while it is read, and if it could not be.
    stat: Option<Stat>,
    _read: Task<()>,
}

/// The tooltip for `commit`'s row.
pub(super) fn tooltip(
    commit: &Commit,
    repo: &Entity<RepoStatus>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let root = repo.read(cx).status().map(|status| status.root.clone());
    let card = cx.new(|cx| CommitCard::new(commit.clone(), root, cx));
    Tooltip::element(move |_, _| card.clone()).build(window, cx)
}

impl CommitCard {
    fn new(commit: Commit, root: Option<std::path::PathBuf>, cx: &mut Context<Self>) -> Self {
        let id = commit.id.clone();
        let read = cx.spawn(async move |this, cx| {
            let Some(root) = root else {
                return;
            };
            let stat = cx
                .background_spawn(async move { vortex_git::stat(&root, &id) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.stat = stat.ok();
                cx.notify();
            });
        });
        Self {
            commit,
            now: SystemTime::now(),
            stat: None,
            _read: read,
        }
    }
}

impl Render for CommitCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let commit = &self.commit;
        let body = (!commit.body.is_empty()).then(|| {
            div()
                .max_h(px(MESSAGE_MAX_HEIGHT))
                .overflow_hidden()
                .child(commit.body.clone())
        });
        let line = |icon: Lucide, text: String| {
            h_flex()
                .gap_2()
                .items_start()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(Icon::new(icon).in_row())
                .child(div().min_w_0().child(text))
        };
        v_flex()
            .id("git-commit-card")
            .test_support()
            .aria_label(SharedString::from(stat_text(self.stat)))
            .w(px(CARD_WIDTH))
            .max_w_full()
            .gap_2()
            .py_1()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(commit.subject.clone()),
                    )
                    .children(body),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(line(
                        Lucide::User,
                        format!("{} <{}>", commit.author, commit.email),
                    ))
                    .child(line(
                        Lucide::Calendar,
                        format!("{} ({} ago)", commit.date, ago(commit.time, self.now)),
                    ))
                    .child(line(Lucide::GitCommitHorizontal, commit.id.clone()))
                    .child(line(Lucide::FileDiff, stat_text(self.stat))),
            )
            .when(!commit.refs.is_empty(), |card| {
                card.child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .children(commit.refs.iter().map(|name| ref_badge(name, cx))),
                )
            })
    }
}

fn stat_text(stat: Option<Stat>) -> String {
    let Some(Stat {
        files,
        added,
        removed,
    }) = stat
    else {
        return "…".to_owned();
    };
    let noun = if files == 1 { "file" } else { "files" };
    format!("{files} {noun} changed, +{added} −{removed}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_of_a_change_reads_in_words() {
        assert_eq!(stat_text(None), "…");
        let stat = |files| Stat {
            files,
            added: 3,
            removed: 1,
        };
        assert_eq!(stat_text(Some(stat(1))), "1 file changed, +3 −1");
        assert_eq!(stat_text(Some(stat(2))), "2 files changed, +3 −1");
    }
}
