use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use ignore::{
    WalkBuilder,
    overrides::{Override, OverrideBuilder},
};

use crate::tree::{TreeNode, leaves};

/// Never listed, whatever the settings hide: git's own folder, and what
/// macOS leaves in every one.
const ALWAYS_HIDDEN: [&str; 2] = [".git", ".DS_Store"];

#[derive(Debug, Clone)]
pub struct ListOptions {
    /// Glob patterns hidden besides [`ALWAYS_HIDDEN`].
    pub exclude: Vec<String>,
    /// Upper bound on returned entries, so a huge tree cannot stall the UI.
    pub limit: usize,
}

/// Project-relative paths, sorted, with directories marked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileList {
    pub entries: Vec<FileEntry>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub is_dir: bool,
    /// Hidden from git by an ignore rule: listed to be seen and opened, and
    /// left out of [`FileList::files`].
    pub ignored: bool,
    /// A folder not walked into: an ignored one, whose files alone would pass
    /// any limit, or a link, which can lead back above itself.
    /// [`list_folder`] reads one.
    pub unread: bool,
}

impl FileList {
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        self.entries
            .iter()
            .filter(|e| !e.is_dir && !e.ignored)
            .map(|e| e.path.as_path())
    }
}

/// Lists the project honoring `.gitignore`, `.ignore` and global git excludes.
/// Dotfiles are shown (as in VSCode); `options.exclude` hides more. What git
/// ignores is listed too, marked so.
pub fn list_files(root: &Path, options: &ListOptions) -> anyhow::Result<FileList> {
    let excluded = overrides(root, &options.exclude)?;
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .overrides(excluded.clone())
        .build();

    let mut list = FileList::default();
    for entry in walker.flatten() {
        let Ok(relative) = entry.path().strip_prefix(root) else {
            continue;
        };
        if relative.as_os_str().is_empty() {
            continue;
        }
        if list.entries.len() >= options.limit {
            list.truncated = true;
            break;
        }
        let linked = entry.path_is_symlink() && entry.path().is_dir();
        list.entries.push(FileEntry {
            path: relative.to_path_buf(),
            is_dir: linked || entry.file_type().is_some_and(|t| t.is_dir()),
            ignored: false,
            unread: linked,
        });
    }
    add_ignored(root, &excluded, options.limit, &mut list);
    list.entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(list)
}

/// What is directly in the folder `folder` of the project that was not walked
/// into, folders first, as the tree lists them.
pub fn list_folder(
    root: &Path,
    folder: &Path,
    options: &ListOptions,
) -> anyhow::Result<Vec<TreeNode>> {
    let excluded = overrides(root, &options.exclude)?;
    let parts = folder
        .ancestors()
        .filter(|part| !part.as_os_str().is_empty());
    let linked = parts
        .map(|part| root.join(part))
        .any(|part| part.is_symlink());
    let entries = children(root, folder, &excluded).take(options.limit);
    let entries = entries.map(|entry| FileEntry {
        ignored: !linked,
        ..entry
    });
    Ok(leaves(entries.collect()))
}

fn overrides(root: &Path, exclude: &[String]) -> anyhow::Result<Override> {
    let mut overrides = OverrideBuilder::new(root);
    let hidden = ALWAYS_HIDDEN.into_iter();
    for pattern in hidden.chain(exclude.iter().map(String::as_str)) {
        overrides
            .add(&format!("!{pattern}"))
            .with_context(|| format!("invalid exclude pattern `{pattern}`"))?;
    }
    overrides.build().context("invalid exclude patterns")
}

/// Adds what the walk skipped as ignored beside what it listed.
fn add_ignored(root: &Path, excluded: &Override, limit: usize, list: &mut FileList) {
    let listed: HashSet<PathBuf> = list.entries.iter().map(|e| e.path.clone()).collect();
    let folders = list.entries.iter().filter(|e| e.is_dir && !e.unread);
    let folders: Vec<PathBuf> = std::iter::once(PathBuf::new())
        .chain(folders.map(|e| e.path.clone()))
        .collect();
    let skipped = folders
        .iter()
        .flat_map(|folder| children(root, folder, excluded))
        .filter(|entry| !listed.contains(&entry.path));
    for entry in skipped {
        if list.entries.len() >= limit {
            list.truncated = true;
            break;
        }
        list.entries.push(entry);
    }
}

/// The entries directly in `folder` that are not excluded, as ignored ones.
fn children<'a>(
    root: &'a Path,
    folder: &Path,
    excluded: &'a Override,
) -> impl Iterator<Item = FileEntry> + use<'a> {
    let read = std::fs::read_dir(root.join(folder));
    read.into_iter()
        .flatten()
        .flatten()
        .filter_map(move |entry| {
            let path = entry.path();
            let is_dir = path.is_dir();
            if excluded.matched(&path, is_dir).is_ignore() {
                return None;
            }
            Some(FileEntry {
                path: path.strip_prefix(root).ok()?.to_path_buf(),
                is_dir,
                ignored: true,
                unread: is_dir,
            })
        })
}

#[cfg(test)]
mod tests {
    use super::{ListOptions, list_files};
    use std::path::{Path, PathBuf};

    fn touch(root: &Path, relative: &str) {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    fn options(exclude: &[&str], limit: usize) -> ListOptions {
        ListOptions {
            exclude: exclude.iter().map(|s| (*s).to_owned()).collect(),
            limit,
        }
    }

    #[test]
    fn honors_gitignore_and_excludes_but_shows_dotfiles() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(root, ".gitignore");
        std::fs::write(root.join(".gitignore"), "target/\n").unwrap();
        touch(root, "src/main.rs");
        touch(root, "target/debug/app");
        touch(root, ".env.example");
        touch(root, "notes.tmp");

        touch(root, ".git/HEAD");

        let list = list_files(root, &options(&["*.tmp"], 100)).unwrap();
        let files: Vec<PathBuf> = list.files().map(Path::to_path_buf).collect();
        assert_eq!(
            files,
            [".env.example", ".gitignore", "src/main.rs"].map(PathBuf::from)
        );
        assert!(!list.truncated);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_a_folder_read_when_opened() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(root, "src/main.rs");
        std::os::unix::fs::symlink(root, root.join("src/back")).unwrap();
        let options = options(&[], 100);
        let list = list_files(root, &options).unwrap();
        let back = list
            .entries
            .iter()
            .find(|entry| entry.path.ends_with("back"));
        assert!(back.is_some_and(|back| back.is_dir && back.unread && !back.ignored));
        assert_eq!(list.entries.len(), 3, "not walked into");
        let inside = super::list_folder(root, Path::new("src/back/src"), &options).unwrap();
        let names: Vec<&str> = inside.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, ["back", "main.rs"]);
        assert!(!inside[1].ignored);
    }

    #[test]
    fn what_git_ignores_is_listed_as_ignored_and_not_walked_into() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(root, "src/.env");
        touch(root, "target/debug/app");
        touch(root, ".git/HEAD");
        std::fs::write(root.join(".gitignore"), "target/\n.env\n").unwrap();

        let options = options(&[".git"], 100);
        let list = list_files(root, &options).unwrap();
        let ignored: Vec<PathBuf> = (list.entries.iter().filter(|entry| entry.ignored))
            .map(|entry| entry.path.clone())
            .collect();
        assert_eq!(ignored, ["src/.env", "target"].map(PathBuf::from));
        let target = super::list_folder(root, Path::new("target"), &options).unwrap();
        assert_eq!(target.len(), 1);
        assert!(target[0].is_dir && target[0].ignored);
    }

    #[test]
    fn stops_at_limit() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a", "b", "c"] {
            touch(dir.path(), name);
        }
        let list = list_files(dir.path(), &options(&[], 2)).unwrap();
        assert_eq!(list.entries.len(), 2);
        assert!(list.truncated);
    }

    #[test]
    fn rejects_invalid_exclude_glob() {
        let dir = tempfile::tempdir().unwrap();
        assert!(list_files(dir.path(), &options(&["a[b"], 10)).is_err());
    }
}
