//! The panel on the chats' left: the active session's files or changes.

use std::{path::PathBuf, time::Duration};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, Pixels, Task, Window,
    component::resizable::{ResizableState, h_resizable, resizable_panel},
    px,
};

use super::Workspace;
use crate::{
    editor_pane,
    files_page::{FilesPage, TREE_WIDTH_REMS},
    git_page::GitPage,
    repo_status::RepoStatus,
    search_page::SearchPage,
    side_panel::{MAX_BAR, Page},
};

const SAVE_DELAY: Duration = Duration::from_millis(500);
/// How often the page in view looks for what changed: a `git status` of a
/// large repository costs more than a glance would.
const POLL: Duration = Duration::from_secs(3);
/// A panel's share of the window until the user sizes it.
const DEFAULT_SHARE: f32 = 0.35;
/// Narrower, neither the chat nor a panel can be used.
pub(super) const MIN_WIDTH: f32 = 280.;
/// The same for a list on its own.
const MIN_LIST: f32 = 180.;
/// A list on its own, until the user sizes it.
const DEFAULT_LIST: f32 = 280.;
/// What is left to a chat by a panel that the user has not sized.
const COMFORTABLE_CHAT: f32 = 420.;

/// The file the panel is kept in, and its next writing.
#[derive(Default)]
pub(super) struct Kept {
    pub(super) file: Option<PathBuf>,
    save: Option<Task<()>>,
}

fn least(wide: bool) -> f32 {
    if wide { MIN_WIDTH } else { MIN_LIST }
}

impl Workspace {
    /// Shows `page`, leaving the keyboard where it is.
    pub(super) fn turn_to(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.side_panel.page = page;
        self.side_panel.open = true;
        self.save_side_panel(cx);
        self.refresh_project(window, cx);
        cx.notify();
    }

    pub(super) fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx).cloned() else {
            Self::needs_project(window, cx);
            return;
        };
        self.turn_to(page, window, cx);
        match page {
            Page::Git => {
                let git = project.read(cx).git_page().clone();
                git.update(cx, |git, cx| git.focus(window, cx));
            }
            Page::Search => {
                // The box to type in is among what was put away.
                self.side_panel.put_away.results = false;
                self.lay_out_pages(cx);
                let search = project.read(cx).search_page().clone();
                search.update(cx, |search, cx| search.focus_query(window, cx));
            }
            Page::Files => {}
        }
    }

    /// Shows `page`, or closes the panel when it shows it already.
    pub(super) fn press_activity(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.side_panel.open && self.side_panel.page == page {
            self.close_side(window, cx);
        } else {
            self.show_page(page, window, cx);
            match page {
                Page::Files => self.focus_tree(window, cx),
                Page::Git => self.bring_changes(cx),
                Page::Search => {}
            }
        }
    }

    pub(super) fn close_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.side_panel.open = false;
        self.save_side_panel(cx);
        self.focus_active_chat(window, cx);
        cx.notify();
    }

    /// Focuses the chat, making room for it when the panel covers it.
    pub fn show_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.uncover_chats(cx);
        self.focus_active_chat(window, cx);
        cx.notify();
    }

    /// Makes room beside the panel if it fills the window. A closed one
    /// covers nothing and reopens as it was.
    pub(super) fn uncover_chats(&mut self, cx: &mut Context<Self>) {
        self.set_browser_maximized(false, cx);
        if self.side_open() {
            self.side_maximized = false;
        }
    }

    pub fn show_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::Files, window, cx);
        self.focus_tree(window, cx);
    }

    pub fn show_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::Git, window, cx);
        self.bring_changes(cx);
    }

    /// Shows the list of changes when it does not fit beside the diff.
    fn bring_changes(&self, cx: &mut Context<Self>) {
        if let Some(project) = self.project(cx).cloned() {
            let git = project.read(cx).git_page().clone();
            git.update(cx, GitPage::bring_list);
        }
    }

    pub fn show_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(Page::Search, window, cx);
    }

    /// Closes the panel, or opens it on the page it was closed on.
    pub fn toggle_side_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.press_activity(self.side_panel.page, window, cx);
    }

    pub(super) fn toggle_maximized(&mut self, cx: &mut Context<Self>) {
        self.side_maximized = !self.side_maximized;
        self.set_browser_maximized(false, cx);
        cx.notify();
    }

    pub(super) fn side_open(&self) -> bool {
        self.side_panel.open
    }

    /// Reads the active project again while the panel shows it.
    pub(super) fn refresh_project(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.side_open() {
            return;
        }
        if let Some(project) = self.project(cx).cloned() {
            project.update(cx, |project, cx| project.refresh(window, cx));
        }
    }

    /// Looks on a timer at what the page in view shows: a command in a
    /// terminal, an agent's edit or another program changes it with nothing
    /// here to hear of it.
    pub(super) fn watch_disk(window: &Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            while this.update_in(cx, Self::look).is_ok() {
                cx.background_executor().timer(POLL).await;
            }
        })
    }

    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx).filter(|_| self.side_open()).cloned() else {
            return;
        };
        if !self.git_in_view() {
            project.update(cx, |project, cx| project.look(window, cx));
            return;
        }
        let project = project.read(cx);
        let (repo, page) = (project.repo().clone(), project.git_page().clone());
        repo.update(cx, RepoStatus::poll);
        page.update(cx, GitPage::fetch_in_time);
    }

    fn git_in_view(&self) -> bool {
        self.side_open() && self.side_panel.page == Page::Git
    }

    /// Saved once it settles: a drag changes it with every move.
    pub(super) fn save_side_panel(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.side_kept.file.clone() else {
            return;
        };
        let panel = self.side_panel;
        let settled = cx.background_executor().timer(SAVE_DELAY);
        self.side_kept.save = Some(cx.background_spawn(async move {
            settled.await;
            if let Err(error) = panel.save(&path) {
                log::warn!("cannot keep the side panel: {error:#}");
            }
        }));
    }

    pub(super) fn toggle_diff(&mut self, cx: &mut Context<Self>) {
        if self.flip_sides(cx) {
            return;
        }
        self.side_panel.put_away.toggle_git_diff();
        self.save_side_panel(cx);
        self.lay_out_pages(cx);
    }

    pub(super) fn toggle_list(&mut self, cx: &mut Context<Self>) {
        if self.flip_sides(cx) {
            return;
        }
        match self.side_panel.page {
            Page::Files => self.side_panel.put_away.tree ^= true,
            Page::Git => self.side_panel.put_away.toggle_git_list(),
            Page::Search => self.side_panel.put_away.results ^= true,
        }
        self.save_side_panel(cx);
        self.lay_out_pages(cx);
    }

    /// Goes to the other side of a page too narrow for both; `false` when
    /// both have room.
    fn flip_sides(&self, cx: &mut Context<Self>) -> bool {
        let Some(project) = self.project(cx).cloned() else {
            return false;
        };
        let project = project.read(cx);
        match self.side_panel.page {
            Page::Files => {
                let files = project.files_page().clone();
                files.update(cx, FilesPage::flip_sides)
            }
            Page::Git => {
                let git = project.git_page().clone();
                git.update(cx, GitPage::flip_sides)
            }
            Page::Search => {
                let search = project.search_page().clone();
                search.update(cx, SearchPage::flip_sides)
            }
        }
    }

    /// Puts away in every project's pages what the side panel keeps away,
    /// so moving to another project or window keeps the same layout.
    pub(super) fn lay_out_pages(&self, cx: &mut Context<Self>) {
        let (away, splits) = (self.side_panel.put_away, self.side_panel.splits);
        let (tree, git) = (away.tree, away.git());
        for (project, _) in &self.projects {
            let project = project.read(cx);
            let (files, git_page) = (project.files_page().clone(), project.git_page().clone());
            let search = project.search_page().clone();
            files.update(cx, |files, cx| {
                files.hide_tree(tree, cx);
                files.set_splits(splits);
            });
            git_page.update(cx, |page, cx| {
                page.hide_sides(git, cx);
                page.set_splits(splits);
            });
            search.update(cx, |page, cx| {
                page.hide_results(away.results, cx);
                page.set_splits(splits);
            });
        }
    }

    /// The side panel while it is open, the chats and the browser.
    pub(super) fn render_work(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        if let Some(start) = self.render_start_page(cx) {
            return start;
        }
        if let Some(browser) = self.maximized_browser(cx) {
            return browser.into_any_element();
        }
        let Some(project) = self.project(cx).filter(|_| self.side_open()) else {
            return self.render_chats(window, cx);
        };
        let side = self.render_side(project, cx);
        if self.side_maximized {
            return side.into_any_element();
        }
        let chats = self.render_chats(window, cx);
        let right = self.side_on_right(cx);
        let wide = self.shows_detail(cx);
        let this = cx.entity().downgrade();
        let resized = move |state: &Entity<ResizableState>, _: &mut Window, cx: &mut App| {
            let sizes = state.read(cx).sizes();
            let width = if right { sizes.get(1) } else { sizes.first() };
            let width = width.copied().map(f32::from);
            let _ = this.update(cx, |this, cx| {
                this.side_panel.set_width(wide, width);
                this.save_side_panel(cx);
            });
        };
        let widths = self.widths(window, cx);
        let side = resizable_panel()
            .size(widths.side)
            .fixed()
            .size_range(widths.side_least..widths.most(widths.side))
            .child(side);
        // The panels beside the chats keep their widths of now.
        let chats = resizable_panel()
            .size_range(widths.least + widths.left + widths.right..Pixels::MAX)
            .child(chats);
        let (first, second) = if right { (chats, side) } else { (side, chats) };
        // Named by side and by what it shows, so each starts its sizes
        // afresh.
        let id = match (right, wide) {
            (true, true) => "chats-and-side",
            (true, false) => "chats-and-list",
            (false, true) => "side-and-chats",
            (false, false) => "list-and-chats",
        };
        h_resizable(format!("{id}-{}", self.arranging.turned))
            .child(first)
            .child(second)
            .on_resize(resized)
            .into_any_element()
    }

    pub(super) fn side_on_right(&self, cx: &App) -> bool {
        crate::config::window_settings(self.shown_root.as_deref(), cx)
            .layout
            .side_panel
            == vortex_settings::Side::Right
    }

    /// Whether the page has a file or a diff open beside its list, which it
    /// shows alone otherwise.
    pub(super) fn shows_detail(&self, cx: &App) -> bool {
        let Some(project) = self.project(cx) else {
            return false;
        };
        let project = project.read(cx);
        match self.side_panel.page {
            Page::Files => project.files_page().read(cx).has_file(cx),
            Page::Git => project.git_page().read(cx).shows_diff(cx),
            Page::Search => project.search_page().read(cx).has_file(cx),
        }
    }

    /// How wide the panel is to be, and its least width.
    pub(super) fn side_wanted(&self, window: &Window, cx: &App) -> (Pixels, Pixels) {
        let wide = self.shows_detail(cx);
        let width = if wide {
            let kept = self.side_panel.page_width.map(px);
            kept.unwrap_or_else(|| Self::readable_width(window, cx))
        } else {
            px(self.side_panel.list_width.unwrap_or(DEFAULT_LIST))
        };
        (width, px(least(wide)))
    }

    /// Enough for a list and lines of code beside it, but not all the room
    /// a chat reads well in.
    fn readable_width(window: &Window, cx: &App) -> Pixels {
        let code = editor_pane::readable_width(cx);
        let list = window.rem_size() * TREE_WIDTH_REMS;
        let chat = px(COMFORTABLE_CHAT + MAX_BAR);
        (list + code).min(window.viewport_size().width - chat)
    }
}

/// A panel's width: `kept` or its default share, leaving `rest` of the window
/// to the others.
pub(super) fn share(kept: Option<f32>, rest: Pixels, window: &Window) -> Pixels {
    let window = window.viewport_size().width;
    let width = kept.map_or(window * DEFAULT_SHARE, px);
    width.min(window - rest).max(px(MIN_WIDTH))
}
