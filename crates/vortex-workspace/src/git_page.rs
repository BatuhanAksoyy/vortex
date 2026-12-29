//! The Git page, which the side panel shows beside the chats: the
//! branch, what changed, the diff of the change picked, and staging and
//! committing by hand.

mod branching;
mod change_menu;
mod changes;
mod commit_card;
mod committing;
mod diff_pane;
mod discarding;
mod fitting;
mod graph_lanes;
mod header;
mod history;
mod hunks;
mod pictures;
mod resolving;
mod showing;
mod sides;
mod syncing;
mod unread;
mod unsaved;

use std::{collections::HashSet, path::PathBuf, time::Instant};

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, ScrollHandle, SharedString,
    Subscription, Task, TestSupportExt, Window,
    component::{
        diff::{DiffFile, DiffState},
        input::TextareaState,
        resizable::{ResizableState, h_resizable, resizable_panel},
    },
    div, px,
};
use vortex_git::{Area, Change, Commit, FilePatch};

pub(crate) use changes::line_counts;

use crate::{
    editor_pane::EditorPane,
    one_side::Side,
    repo_status::{RepoStatus, StatusRead},
    side_panel::{SidePanel, Split, SplitMoved, Splits},
};

const LIST_WIDTH_REMS: f32 = 17.0;

pub enum GitPageEvent {
    /// Show the file at this path in the editor.
    OpenFile(PathBuf),
    /// The commit settings, on the project's tab.
    CommitSettings,
    /// The user picked something to see in the diff, which is put away.
    ShowDiff,
}

/// Something whose files are all shown in one diff.
enum Whole {
    /// By its hash.
    Commit(String),
    /// What a chat's turn changed.
    Turn,
}

pub struct GitPage {
    repo: Entity<RepoStatus>,
    editors: [Entity<EditorPane>; 2],
    selected: Option<Change>,
    /// A file asked for that git's last reading did not list, by its path
    /// in the project.
    wanted: Option<PathBuf>,
    /// The sections folded away.
    collapsed: HashSet<Area>,
    list_hidden: bool,
    /// The diff side closed, leaving the list the whole page.
    diff_hidden: bool,
    list_focus: FocusHandle,
    list_scroll: ScrollHandle,
    diff: Entity<DiffState>,
    /// The patch `diff` shows, so reading it again unchanged keeps the
    /// scroll position; `None` while it loads.
    patch: Option<Result<String, String>>,
    diff_load: Option<Task<()>>,
    /// The patch again, when it can be taken apart.
    parts: Option<FilePatch>,
    pictures: pictures::Pictures,
    /// Whether the diff wraps long lines; `None` as the settings say.
    wraps: Option<bool>,
    fit: fitting::Fit,
    commits: Vec<Commit>,
    /// Where each of `commits` sits in the graph beside them.
    graph: Vec<vortex_git::GraphRow>,
    /// What the diff shows all the changes of, instead of one change.
    whole: Option<Whole>,
    log_load: Option<Task<()>>,
    message: Entity<TextareaState>,
    /// The staging or commit running; the others wait for it.
    write: Option<Task<()>>,
    write_error: Option<SharedString>,
    about: syncing::About,
    about_load: Option<Task<()>>,
    /// When the remote was last read by itself, and that reading.
    fetching: Option<(Instant, Task<()>)>,
    new_branch: Option<branching::NewBranch>,
    beginning: unread::Beginning,
    /// Only the history's heading is shown.
    history_folded: bool,
    /// The list beside the diff; held here, not by the window, so it
    /// outlives the panel being closed.
    split: Entity<ResizableState>,
    /// The dividers as the last start left them.
    kept_splits: Splits,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<GitPageEvent> for GitPage {}
impl EventEmitter<SplitMoved> for GitPage {}

impl GitPage {
    pub fn new(
        repo: Entity<RepoStatus>,
        editors: [Entity<EditorPane>; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.on_release(Self::drop_pictures).detach();
        let status_read = cx.subscribe_in(&repo, window, |this, _, _: &StatusRead, window, cx| {
            this.follow(window, cx);
        });
        let message = committing::new_message(window, cx);
        let typed = committing::follow_message(&message, window, cx);
        Self {
            repo,
            editors,
            selected: None,
            wanted: None,
            collapsed: HashSet::new(),
            list_hidden: false,
            diff_hidden: false,
            list_focus: cx.focus_handle(),
            list_scroll: ScrollHandle::new(),
            diff: cx.new(|cx| DiffState::new([], cx)),
            patch: None,
            diff_load: None,
            parts: None,
            pictures: pictures::Pictures::default(),
            wraps: None,
            fit: fitting::Fit::default(),
            commits: Vec::new(),
            graph: Vec::new(),
            whole: None,
            log_load: None,
            message,
            write: None,
            write_error: None,
            about: syncing::About::default(),
            about_load: None,
            fetching: None,
            new_branch: None,
            beginning: unread::Beginning::default(),
            history_folded: false,
            split: cx.new(|_| ResizableState::default()),
            kept_splits: Splits::default(),
            _subscriptions: [status_read, typed],
        }
    }

    /// The settings of the project the page shows.
    fn settings(&self, cx: &gpui_kit::App) -> vortex_settings::Settings {
        crate::config::settings_at(self.repo.read(cx).project(), cx)
    }

    /// Keeps the change picked after a new reading: the same one, or the
    /// same file in another area, as after staging it.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_for_left_out(cx);
        self.read_log(cx);
        self.read_about(window, cx);
        let showed = self.show_wanted(cx);
        self.wanted = None;
        if showed || self.whole.is_some() {
            return;
        }
        let changes = self.ordered(cx);
        let kept = self.selected.as_ref().and_then(|selected| {
            let same_file = |change: &&Change| change.path == selected.path;
            let mut same = changes.iter().filter(same_file);
            let same_area = same.clone().find(|change| change.area == selected.area);
            same_area.or_else(|| same.next())
        });
        let next = kept.or_else(|| changes.first()).cloned();
        self.select(next, cx);
    }

    /// Asks for the diff to be shown again when the user put it away and
    /// picks something to look at; not for the page picking by itself.
    fn reveal_diff(&self, cx: &mut Context<Self>) {
        if self.diff_hidden {
            cx.emit(GitPageEvent::ShowDiff);
        }
    }

    /// Every change, section by section as listed.
    fn ordered(&self, cx: &Context<Self>) -> Vec<Change> {
        let status = self.repo.read(cx).status();
        let mut changes = status.map_or_else(Vec::new, |status| status.changes.clone());
        changes.sort_by_key(|change| change.area);
        changes
    }

    /// The changes in sections that are open, which the arrows go through.
    fn reachable(&self, cx: &Context<Self>) -> Vec<Change> {
        let mut changes = self.ordered(cx);
        changes.retain(|change| !self.collapsed.contains(&change.area));
        changes
    }

    fn select(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        let same = match (&self.selected, &change) {
            (Some(old), Some(new)) => old.area == new.area && old.path == new.path,
            (old, new) => old.is_none() && new.is_none(),
        };
        self.whole = None;
        self.selected.clone_from(&change);
        if !same {
            self.patch = None;
        }
        self.diff_load = None;
        let root = self
            .repo
            .read(cx)
            .status()
            .map(|status| status.root.clone());
        if let (Some(change), Some(root)) = (change, root) {
            let read = cx.background_spawn(async move { vortex_git::diff(&root, &change) });
            self.diff_load = Some(cx.spawn(async move |this, cx| {
                let patch = read.await;
                let _ = this.update(cx, |this, cx| this.show_diff(patch, cx));
            }));
        }
        cx.notify();
    }

    fn show_diff(&mut self, patch: anyhow::Result<String>, cx: &mut Context<Self>) {
        let patch = patch.map_err(|error| format!("Cannot read the diff: {error:#}"));
        if self.patch.as_ref() == Some(&patch) {
            return;
        }
        let parsed = patch.and_then(|patch| match DiffFile::parse(&patch) {
            Ok(files) => Ok((patch, files)),
            Err(error) => Err(format!("Cannot show the diff: {error}")),
        });
        self.patch = Some(parsed.map(|(patch, files)| {
            self.diff.update(cx, |diff, cx| {
                diff.set_selected_lines(None, cx);
                diff.set_files(files, cx);
            });
            patch
        }));
        let patch = self.patch.as_ref().and_then(|patch| patch.as_ref().ok());
        let patch = patch.cloned().unwrap_or_default();
        self.read_parts(&patch);
        self.read_pictures(cx);
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let changes = self.reachable(cx);
        let at = self.position(&changes);
        let next = match (at, forward) {
            (Some(at), true) => at + 1,
            (Some(at), false) => at.wrapping_sub(1),
            (None, _) => 0,
        };
        if let Some(change) = changes.get(next) {
            self.scroll_to(change, cx);
            self.select(Some(change.clone()), cx);
            self.reveal_diff(cx);
        }
    }

    fn position(&self, changes: &[Change]) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        changes.iter().position(|change| change == selected)
    }

    pub fn set_splits(&mut self, splits: Splits) {
        self.kept_splits = splits;
    }

    /// Whether something is picked to be shown beside the list.
    pub fn has_diff(&self, cx: &gpui_kit::App) -> bool {
        self.repo.read(cx).status().is_some() && (self.selected.is_some() || self.whole.is_some())
    }

    pub fn shows_diff(&self, cx: &gpui_kit::App) -> bool {
        self.has_diff(cx) && !self.diff_hidden
    }

    /// Puts away the list of changes, leaving the diff, or the diff,
    /// leaving the list, as the side panel keeps them.
    pub fn hide_sides(&mut self, (list, diff): (bool, bool), cx: &mut Context<Self>) {
        if (self.list_hidden, self.diff_hidden) != (list, diff) {
            (self.list_hidden, self.diff_hidden) = (list, diff);
            cx.notify();
        }
    }

    fn toggle_section(&mut self, area: Area, cx: &mut Context<Self>) {
        if !self.collapsed.remove(&area) {
            self.collapsed.insert(area);
        }
        cx.notify();
    }

    fn open_selected(&self, cx: &mut Context<Self>) {
        if let Some(change) = self.selected.clone() {
            self.open_change(&change, cx);
        }
    }

    /// Opens `change`'s file in the editor, unless it is gone.
    fn open_change(&self, change: &Change, cx: &mut Context<Self>) {
        if let Some(path) = self.openable(change, cx) {
            cx.emit(GitPageEvent::OpenFile(path));
        }
    }

    /// The change's file, unless it is gone.
    fn openable(&self, change: &Change, cx: &Context<Self>) -> Option<PathBuf> {
        let root = &self.repo.read(cx).status()?.root;
        (change.kind != vortex_git::Kind::Deleted).then(|| root.join(&change.path))
    }

    fn on_list_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "down" => self.step(true, cx),
            "up" => self.step(false, cx),
            "enter" => self.open_selected(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for GitPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().id("git-page").test_support().size_full();
        if let Some(note) = self.render_unread(cx) {
            return page.child(note);
        }
        self.fit_diff_mode(cx);
        let page = page
            .relative()
            .child(self.fit.sides.measure(cx.entity_id()));
        let alone = self.fit.sides.alone(cx);
        if !self.shows_diff(cx) || alone == Some(Side::List) {
            // Never both put away.
            return page.child(self.render_sides(cx));
        }
        if alone == Some(Side::Detail) {
            return page.child(self.render_diff(cx));
        }
        let list_hidden = self.list_hidden;
        let list = (!list_hidden).then(|| self.render_sides(cx));
        let width = self.kept_splits.get(Split::Changes);
        let width = width.map_or(window.rem_size() * LIST_WIDTH_REMS, px);
        page.child(
            h_resizable("git-panels")
                .on_resize(SidePanel::follow_split(Split::Changes, 0, cx))
                .with_state(&self.split)
                .child(
                    resizable_panel()
                        .size(width)
                        .fixed()
                        .visible(!list_hidden)
                        .children(list),
                )
                .child(resizable_panel().child(self.render_diff(cx))),
        )
    }
}
