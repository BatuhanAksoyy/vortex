//! Noticing that files were made, deleted or changed by a command in a
//! terminal, an agent at work or another program. The folders listed and the
//! files open are looked at on a timer, by the time they were last written:
//! that costs little, works alike on every system, and needs no watch for
//! each folder, of which systems give out only so many.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use gpui_kit::{AppContext as _, Context, Task, Window};
use vortex_project::{FileList, TreeNode};

use super::{Project, finding};
use crate::repo_status::RepoStatus;

type Written = Option<(SystemTime, u64)>;
/// A folder, and when it was written last: with every file it gets or loses.
pub(super) type Folder = (PathBuf, Written);

#[derive(Default)]
pub(super) struct Watching {
    /// The folders as they were listed last.
    folders: Vec<Folder>,
    /// The files open at the last look.
    files: Vec<(PathBuf, Written)>,
    /// One at a time: a slow disk may take longer than the timer.
    look: Option<Task<()>>,
}

/// When what is at `path` was written, and how long it is.
fn written(path: &Path) -> Written {
    let about = std::fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

fn seen(paths: impl Iterator<Item = PathBuf>) -> Vec<(PathBuf, Written)> {
    paths
        .map(|path| {
            let written = written(&path);
            (path, written)
        })
        .collect()
}

/// The project's files as they were listed.
pub(super) struct Scan {
    pub files: Arc<[PathBuf]>,
    /// The files and the folders.
    pub places: Arc<[PathBuf]>,
    pub tree: Vec<TreeNode>,
    pub folders: Vec<Folder>,
    /// Whether the listing hit the entry limit.
    pub truncated: bool,
}

impl Scan {
    pub fn of(root: &Path, list: &FileList) -> Self {
        Self {
            files: list.files().map(Path::to_path_buf).collect(),
            places: finding::places(list).into(),
            tree: vortex_project::build_tree(list),
            folders: folders(root, list),
            truncated: list.truncated,
        }
    }
}

/// The folders of `list` that were read, and `root`, as they are now.
fn folders(root: &Path, list: &FileList) -> Vec<Folder> {
    let read = list
        .entries
        .iter()
        .filter(|entry| entry.is_dir && !entry.unread && !entry.ignored);
    let inside = read.map(|entry| root.join(&entry.path));
    seen(std::iter::once(root.to_owned()).chain(inside))
}

impl Project {
    pub(super) fn listed(&mut self, folders: Vec<Folder>) {
        self.watching.folders = folders;
    }

    /// Looks for what changed on disk since the last look, and shows it.
    pub fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Nothing to compare with before the first listing.
        if self.watching.look.is_some() || self.watching.folders.is_empty() {
            return;
        }
        let folders = self.watching.folders.clone();
        let open: Vec<PathBuf> = self
            .editors(cx)
            .iter()
            .flat_map(|editor| editor.read(cx).open_paths(cx))
            .collect();
        let looked = cx.background_spawn(async move {
            let moved = folders.iter().any(|(path, was)| written(path) != *was);
            (moved, seen(open.into_iter()))
        });
        self.watching.look = Some(cx.spawn_in(window, async move |this, cx| {
            let (moved, files) = looked.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.watching.look = None;
                this.follow_disk(moved, files, window, cx);
            });
        }));
    }

    fn follow_disk(
        &mut self,
        moved: bool,
        files: Vec<(PathBuf, Written)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let last = std::mem::replace(&mut self.watching.files, files);
        let changed = self.watching.files.iter().any(|(path, now)| {
            let was = last.iter().find(|(known, _)| known == path);
            was.is_some_and(|(_, was)| was != now)
        });
        if moved {
            self.scan_files(window, cx);
        }
        if moved || changed {
            self.repo.update(cx, RepoStatus::refresh);
        }
        if changed {
            for editor in self.editors(cx) {
                editor.update(cx, |editor, cx| editor.refresh(window, cx));
            }
        }
    }
}
