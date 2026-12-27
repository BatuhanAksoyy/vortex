//! Over the changes: which repository and branch they are of, how far that
//! is from its remote, and how much changed.

use std::{path::PathBuf, time::SystemTime};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, Entity, SharedString, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Disableable as _, Icon, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        v_flex,
    },
    div,
};
use vortex_chat::scale::{BAR_HEIGHT, ScaledButton as _, ScaledIcon as _, ScaledText as _};
use vortex_git::{Counts, Status};

use super::{GitPage, GitPageEvent, changes::line_counts};
use crate::{repo_status::RepoStatus, session_list::ago};

impl GitPage {
    pub(super) fn render_header(
        &self,
        status: Option<&Status>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let branch = match status {
            Some(status) => status.branch.as_deref().unwrap_or("No branch"),
            None => "Git",
        };
        let button = |id, icon, tooltip: SharedString| {
            let button = Button::new(id).ghost();
            button.control_icon(icon).tooltip(tooltip)
        };
        let fetch = self.about.has_remote.then(|| {
            button("git-fetch", Lucide::CloudDownload, self.fetch_tip().into())
                .disabled(self.write.is_some())
                .on_click(cx.listener(|this, _, window, cx| this.fetch(window, cx)))
        });
        let repo = self.repo.clone();
        let bar = || {
            h_flex()
                .gap_1()
                .px_3()
                .min_h(BAR_HEIGHT)
                .border_b_1()
                .border_color(theme.border)
        };
        v_flex()
            .flex_none()
            .children(self.render_repositories(cx).map(|it| bar().child(it)))
            .child(
                bar()
                    .id("git-header")
                    .test_support()
                    .child(Icon::new(Lucide::GitBranch).in_row())
                    .child(self.render_branch_menu(branch, cx))
                    .children(fetch)
                    .child(
                        button(
                            "git-commit-settings",
                            Lucide::Settings,
                            "Commit rules".into(),
                        )
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(GitPageEvent::CommitSettings);
                        })),
                    )
                    .child(
                        button("git-refresh", Lucide::RefreshCw, "Refresh".into())
                            .on_click(move |_, _, cx| repo.update(cx, RepoStatus::refresh)),
                    ),
            )
            .children(status.map(|status| self.render_state(status, cx)))
    }

    /// Under the branch: how much changed, how far it is from its remote,
    /// and what is under way.
    fn render_state(&self, status: &Status, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        v_flex()
            .gap_1()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(theme.border)
            .children(self.render_new_branch(cx))
            .child(totals(status, theme))
            .children(self.render_sync(status, cx))
            .children(self.render_ongoing(status, cx))
    }

    fn fetch_tip(&self) -> String {
        let Some(fetched) = self.about.fetched else {
            return "Fetch".to_owned();
        };
        match ago(fetched, SystemTime::now()).as_str() {
            "now" => "Fetch (last just now)".to_owned(),
            ago => format!("Fetch (last {ago} ago)"),
        }
    }

    /// The repository shown, as a menu of the others in the project's folder.
    fn render_repositories(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let repo = self.repo.read(cx);
        let choices = repo.choices();
        let shown = repo.status()?.root.clone();
        let project = repo.project().to_path_buf();
        let is_shown = move |folder: &std::path::Path| {
            vortex_sys::canonical(&project.join(folder))
                .is_ok_and(|real| vortex_sys::canonical(&shown).is_ok_and(|shown| shown == real))
        };
        let now = choices.iter().find(|(folder, ..)| is_shown(folder))?;
        let name = SharedString::from(now.1.clone());
        let now = now.0.clone();
        let repo = self.repo.clone();
        Some(
            Button::new("git-repository")
                .ghost()
                .control()
                .icon(Icon::new(Lucide::Folder).in_row())
                .label(name)
                .dropdown_caret(true)
                .tooltip("Repositories in this folder")
                .dropdown_menu(move |menu, _, _| {
                    let items = choices.iter().map(|(folder, name, changed)| {
                        let label = match changed {
                            0 => name.clone(),
                            changed => format!("{name} ({changed} changed)"),
                        };
                        let item = PopupMenuItem::new(label).checked(*folder == now);
                        item.on_click(pick(folder.clone(), repo.clone()))
                    });
                    items.fold(menu, PopupMenu::item)
                }),
        )
    }
}

fn pick(
    folder: PathBuf,
    repo: Entity<RepoStatus>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| repo.update(cx, |repo, cx| repo.pick(folder.clone(), cx))
}

fn totals(status: &Status, theme: &Theme) -> impl IntoElement + use<> {
    let files: std::collections::HashSet<_> =
        status.changes.iter().map(|change| &change.path).collect();
    let text = match files.len() {
        0 => "No changes".to_owned(),
        1 => "1 file changed".to_owned(),
        count => format!("{count} files changed"),
    };
    let mut total = Counts::default();
    for counts in status.changes.iter().filter_map(|c| status.counts(c)) {
        total.added += counts.added;
        total.removed += counts.removed;
    }
    h_flex()
        .id("git-totals")
        .test_support()
        .gap_2()
        .text_caption()
        .text_color(theme.muted_foreground)
        .child(div().child(text))
        .child(line_counts(total, theme))
}
