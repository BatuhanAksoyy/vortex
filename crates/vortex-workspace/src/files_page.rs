//! The Files page, which the side panel shows beside the chats: the
//! project's files as a tree beside the editor.

mod drags;
mod header;
mod ignored;
mod keys;
mod operations;
mod split;
mod tree;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, FocusHandle, ScrollStrategy, SharedString,
    Subscription, Task, Window,
    component::{
        resizable::{ResizableState, h_resizable, resizable_panel},
        tree::{TreeEvent, TreeState},
    },
    div, px,
};
use vortex_project::TreeNode;

use crate::{
    bar_commands::Room,
    editor_pane::{self, EditorPane, Keyboard, Request},
    one_side::{OneSide, Side},
    project::OpenFiles,
    repo_status::RepoStatus,
    side_panel::{SidePanel, Split, SplitMoved, Splits},
};

pub const TREE_WIDTH_REMS: f32 = 15.0;

/// The project's files need listing again.
pub struct FilesChanged;

impl EventEmitter<FilesChanged> for FilesPage {}
impl EventEmitter<SplitMoved> for FilesPage {}

pub struct FilesPage {
    root: PathBuf,
    tree: Entity<TreeState>,
    /// Where Tab stops for the tree; see `keys`.
    tree_stop: FocusHandle,
    editor: Entity<EditorPane>,
    repo: Entity<RepoStatus>,
    /// What the tree shows, so the same listing leaves it alone.
    nodes: Vec<TreeNode>,
    /// The folder is not there, which shows in place of the tree.
    gone: bool,
    kinds: Rc<ignored::Kinds>,
    /// The ignored folders read so far.
    loaded: ignored::Loaded,
    /// The folders open, kept when the files are listed again.
    expanded: HashSet<SharedString>,
    /// The file chosen to compare another with.
    to_compare: Option<PathBuf>,
    /// A file to select that the tree did not list yet.
    pending: Option<PathBuf>,
    /// The file last selected because the editor showed it.
    followed: Option<PathBuf>,
    tree_hidden: bool,
    sides: OneSide,
    /// How wide the tree's header is.
    room: Room,
    /// Opens what was open at the last start.
    opening: Option<Task<()>>,
    /// Held here, not by the window, so the split the user sized outlives
    /// the panel being closed.
    tree_split: Entity<ResizableState>,
    /// The same, while the tree is on the right.
    split_right: Entity<ResizableState>,
    /// The dividers as the last start left them.
    kept_splits: Splits,
    split: split::Split,
    _subscriptions: [Subscription; 3],
}

impl FilesPage {
    pub fn new(
        root: PathBuf,
        [editor, aside]: [Entity<EditorPane>; 2],
        repo: Entity<RepoStatus>,
        cx: &mut Context<Self>,
    ) -> Self {
        let tree = cx.new(|cx| TreeState::new(cx));
        let subscriptions = [
            cx.observe(&editor, |this, _, cx| this.follow_editor(cx)),
            cx.observe(&repo, |_, _, cx| cx.notify()),
            cx.subscribe(&tree, |this, _, event: &TreeEvent, cx| match event {
                TreeEvent::Expanded(id) => {
                    // Those above too, which show as one with it until
                    // something is put beside it.
                    let above = Path::new(id.as_ref()).ancestors().map(path_id);
                    this.expanded.extend(above);
                    cx.notify();
                    this.read_ignored(id.clone(), cx);
                }
                TreeEvent::Collapsed(id) => {
                    this.expanded.remove(id);
                    cx.notify();
                }
            }),
        ];
        Self {
            root,
            tree,
            tree_stop: cx.focus_handle(),
            editor,
            repo,
            nodes: Vec::new(),
            gone: false,
            kinds: Rc::default(),
            loaded: ignored::Loaded::new(),
            expanded: HashSet::new(),
            to_compare: None,
            pending: None,
            followed: None,
            tree_hidden: false,
            sides: OneSide::default(),
            room: Room::default(),
            opening: None,
            tree_split: cx.new(|_| ResizableState::default()),
            split_right: cx.new(|_| ResizableState::default()),
            kept_splits: Splits::default(),
            split: split::Split::new(aside, cx),
            _subscriptions: subscriptions,
        }
    }

    /// Opens the files and folders that were open at the last start.
    pub fn open_kept(&mut self, kept: OpenFiles, window: &mut Window, cx: &mut Context<Self>) {
        let folders = kept.folders.into_iter().map(SharedString::from);
        self.expanded.extend(folders);
        let editors = self.editors().map(|editor| editor.downgrade());
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            for (editor, tabs) in editors.iter().zip(kept.panes) {
                editor_pane::open_kept(editor, tabs, cx).await;
            }
            let _ = this.update(cx, |this, _| this.opening = None);
        }));
    }

    /// What to open at the next start; `None` while what the last one left
    /// is still being opened.
    pub fn to_keep(&self, cx: &gpui_kit::App) -> Option<OpenFiles> {
        if self.opening.is_some() {
            return None;
        }
        let folders = self.expanded.iter().filter(|folder| !folder.is_empty());
        Some(OpenFiles {
            panes: self.editors().map(|editor| editor.read(cx).kept_tabs(cx)),
            folders: folders.map(ToString::to_string).collect(),
        })
    }

    pub fn set_files(&mut self, nodes: Vec<TreeNode>, cx: &mut Context<Self>) {
        if self.nodes != nodes {
            self.nodes = nodes;
            self.show_listing(cx);
        }
        // What an ignored folder holds changes without the listing doing so.
        for id in self.loaded.keys() {
            self.read_ignored(id.clone(), cx);
        }
        if let Some(pending) = self.pending.take() {
            self.reveal(&pending, cx);
        }
    }

    pub fn set_gone(&mut self, gone: bool, cx: &mut Context<Self>) {
        if self.gone != gone {
            self.gone = gone;
            cx.notify();
        }
    }

    /// Shows the tree for entries that changed.
    fn show_listing(&mut self, cx: &mut Context<Self>) {
        self.kinds = Rc::new(ignored::Kinds::of(&self.nodes, &self.loaded));
        self.show_nodes(cx);
    }

    fn show_nodes(&self, cx: &mut Context<Self>) {
        let items = ignored::items(&self.nodes, &self.expanded, &self.loaded);
        self.tree.update(cx, |tree, cx| {
            let selected = tree.selected_item().map(|item| item.id.clone());
            tree.set_items(items, cx);
            let index = selected.and_then(|id| tree.index_of(&id));
            tree.set_selected_index(index, cx);
        });
    }

    fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.expanded.clear();
        self.show_nodes(cx);
        cx.notify();
    }

    /// Whether a file is open beside the tree.
    pub fn has_file(&self, cx: &gpui_kit::App) -> bool {
        let mut panes = [&self.editor, self.split.aside()].into_iter();
        panes.any(|pane| !pane.read(cx).is_empty())
    }

    /// Puts away the tree, leaving the editor, as the side panel keeps it.
    pub fn hide_tree(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if self.tree_hidden != hidden {
            self.tree_hidden = hidden;
            cx.notify();
        }
    }

    /// Goes between the tree and the editor; `false` when both show.
    pub fn flip_sides(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.sides.flip(cx)
    }

    pub fn set_splits(&mut self, splits: Splits) {
        self.kept_splits = splits;
    }

    /// Selects `relative` in the tree, opening the folders above it.
    pub fn reveal(&mut self, relative: &Path, cx: &mut Context<Self>) {
        let id = path_id(relative);
        let listed = self.tree.update(cx, |tree, cx| {
            tree.reveal_item(&id, ScrollStrategy::Nearest, cx);
            let index = tree.index_of(&id);
            tree.set_selected_index(index, cx);
            index.is_some()
        });
        self.pending = (!listed).then(|| relative.to_path_buf());
    }

    /// Selects the file the editor switched to.
    fn follow_editor(&mut self, cx: &mut Context<Self>) {
        let active = self.active_editor(cx).read(cx).active_path(cx);
        let active = active.map(Path::to_path_buf);
        if active != self.followed {
            self.followed.clone_from(&active);
            let relative = active
                .as_deref()
                .and_then(|p| p.strip_prefix(&self.root).ok());
            if let Some(relative) = relative {
                self.reveal(relative, cx);
            }
        }
        cx.notify();
    }

    fn open(
        &mut self,
        relative: &Path,
        keyboard: Keyboard,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let request = Request {
            keyboard,
            ..Request::at(self.root.join(relative), None)
        };
        self.open_in_editor(request, window, cx);
    }

    fn is_folder(&self, id: &str) -> bool {
        self.kinds.folders.contains(id)
    }

    fn selected(&self, cx: &Context<Self>) -> Option<PathBuf> {
        let item = self.tree.read(cx).selected_item()?;
        if ignored::is_stand_in(&item.id) {
            return None;
        }
        Some(PathBuf::from(item.id.as_ref()))
    }
}

/// A project-relative path as the tree knows it: with `/` between its parts
/// on every system, so it reads back with [`PathBuf::from`] everywhere.
pub(super) fn path_id(relative: &Path) -> SharedString {
    vortex_sys::slashed(relative).into()
}

impl Render for FilesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_tree_stop(window, cx);
        // The tree has it all until there is a file to show beside it.
        if !self.has_file(cx) {
            return self.side(cx).into_any_element();
        }
        let alone = self.sides.alone(cx);
        let shown = match alone {
            Some(Side::List) => self.side(cx).into_any_element(),
            Some(Side::Detail) => self.render_editors(cx),
            None => self.render_both(window, cx),
        };
        div()
            .relative()
            .size_full()
            .child(self.sides.measure(cx.entity_id()))
            .child(shown)
            .into_any_element()
    }
}

impl FilesPage {
    fn render_both(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let editor = self.render_editors(cx);
        let side = (!self.tree_hidden).then(|| self.side(cx));
        let width = self.kept_splits.get(Split::Tree);
        let width = width.map_or(window.rem_size() * TREE_WIDTH_REMS, px);
        let tree = resizable_panel()
            .size(width)
            .fixed()
            .visible(!self.tree_hidden)
            .children(side);
        let editor = resizable_panel().child(editor);
        if self.tree_on_right(cx) {
            // A split of its own: the sizes are kept by their order.
            return h_resizable("files-page-tree-right")
                .with_state(&self.split_right)
                .child(editor)
                .child(tree)
                .on_resize(SidePanel::follow_split(Split::Tree, 1, cx))
                .into_any_element();
        }
        h_resizable("files-page")
            .with_state(&self.tree_split)
            .child(tree)
            .child(editor)
            .on_resize(SidePanel::follow_split(Split::Tree, 0, cx))
            .into_any_element()
    }
}
