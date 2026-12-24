//! The tree's items, and the folders the listing does not walk into, those
//! git ignores and links, each read when the user opens it.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use gpui_kit::prelude::*;
use gpui_kit::{Context, SharedString, component::tree::TreeItem};
use vortex_project::{ListOptions, TreeNode};

use super::{FilesPage, path_id};
use crate::{config, project::MAX_ENTRIES};

/// The folders read so far, by their id in the tree.
pub(super) type Loaded = HashMap<SharedString, Vec<TreeNode>>;

/// What the rows need to know of the tree's entries.
#[derive(Default)]
pub(super) struct Kinds {
    pub folders: HashSet<SharedString>,
    pub ignored: HashSet<SharedString>,
    unread: HashSet<SharedString>,
}

impl Kinds {
    pub fn of(nodes: &[TreeNode], loaded: &Loaded) -> Self {
        let mut kinds = Self::default();
        kinds.add(nodes, loaded);
        kinds
    }

    fn add(&mut self, nodes: &[TreeNode], loaded: &Loaded) {
        for node in nodes {
            let id = path_id(&node.path);
            if node.ignored {
                self.ignored.insert(id.clone());
            }
            if node.unread {
                self.unread.insert(id.clone());
            }
            if node.is_dir {
                self.add(children(node, loaded).unwrap_or_default(), loaded);
                self.folders.insert(id);
            }
        }
    }
}

/// A folder's entries; `None` for one not read yet.
fn children<'a>(node: &'a TreeNode, loaded: &'a Loaded) -> Option<&'a [TreeNode]> {
    if node.unread {
        loaded.get(&path_id(&node.path)).map(Vec::as_slice)
    } else {
        Some(&node.children)
    }
}

/// Whether `id` is the row standing in for an ignored folder's entries: a
/// path ending in the separator, which no entry's does.
pub(super) fn is_stand_in(id: &str) -> bool {
    id.ends_with('/')
}

/// The tree's items, keyed by path.
pub(super) fn items(
    nodes: &[TreeNode],
    expanded: &HashSet<SharedString>,
    loaded: &Loaded,
) -> Vec<TreeItem> {
    nodes
        .iter()
        .map(|node| {
            let (node, name) = compact(node);
            let id = path_id(&node.path);
            let mut under = match children(node, loaded) {
                Some(nodes) => items(nodes, expanded, loaded),
                None => Vec::new(),
            };
            // A tree item opens only while it has something under it.
            if under.is_empty() && node.unread {
                let read = loaded.contains_key(&id);
                let said = if read { "Empty" } else { "Loading…" };
                under.push(TreeItem::new(format!("{id}/"), said));
            }
            let open = expanded.contains(&id);
            TreeItem::new(id, name).children(under).expanded(open)
        })
        .collect()
}

/// The folder a chain of folders with nothing else in them ends in, and the
/// chain as one name: `src/main/java`.
fn compact(node: &TreeNode) -> (&TreeNode, String) {
    let (mut last, mut name) = (node, node.name.clone());
    while !last.unread
        && let [only] = last.children.as_slice()
        && only.is_dir
        && !only.unread
    {
        last = only;
        name = format!("{name}/{}", only.name);
    }
    (last, name)
}

impl FilesPage {
    /// Reads the folder `id`, not walked into, again or for the first time.
    pub(super) fn read_ignored(&self, id: SharedString, cx: &mut Context<Self>) {
        if !self.kinds.unread.contains(&id) {
            return;
        }
        let root = self.root.clone();
        let folder = PathBuf::from(id.as_ref());
        let options = ListOptions {
            exclude: config::settings(cx).files.exclude.clone(),
            limit: MAX_ENTRIES,
        };
        let read = cx
            .background_spawn(async move { vortex_project::list_folder(&root, &folder, &options) });
        cx.spawn(async move |this, cx| {
            let found = read.await.unwrap_or_else(|error| {
                log::warn!("cannot list an ignored folder: {error:#}");
                Vec::new()
            });
            let _ = this.update(cx, |this, cx| this.ignored_read(id, found, cx));
        })
        .detach();
    }

    fn ignored_read(&mut self, id: SharedString, found: Vec<TreeNode>, cx: &mut Context<Self>) {
        if self.loaded.get(&id) == Some(&found) {
            return;
        }
        self.loaded.insert(id, found);
        self.show_listing(cx);
    }
}
