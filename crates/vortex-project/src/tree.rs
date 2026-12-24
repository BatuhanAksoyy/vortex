use std::{
    cmp::Ordering,
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use crate::files::{FileEntry, FileList};

/// A file tree node. Children are sorted directories first, then by name,
/// whatever its case, with numbers in it by their value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub ignored: bool,
    /// A folder whose children are not known until it is read.
    pub unread: bool,
    pub children: Vec<TreeNode>,
}

#[derive(Default)]
struct Builder {
    is_dir: bool,
    ignored: bool,
    unread: bool,
    children: BTreeMap<String, Builder>,
}

#[must_use]
pub fn build_tree(list: &FileList) -> Vec<TreeNode> {
    let mut root = Builder::default();
    for entry in &list.entries {
        let mut node = &mut root;
        let components: Vec<String> = entry
            .path
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        let last_index = components.len().saturating_sub(1);
        for (index, name) in components.into_iter().enumerate() {
            node = node.children.entry(name).or_default();
            node.is_dir |= index < last_index || entry.is_dir;
            node.ignored |= index == last_index && entry.ignored;
            node.unread |= index == last_index && entry.unread;
        }
    }
    finish(root.children, Path::new(""))
}

fn finish(children: BTreeMap<String, Builder>, parent: &Path) -> Vec<TreeNode> {
    let mut nodes: Vec<TreeNode> = children
        .into_iter()
        .map(|(name, builder)| {
            let path = parent.join(&name);
            TreeNode {
                children: finish(builder.children, &path),
                is_dir: builder.is_dir,
                ignored: builder.ignored,
                unread: builder.unread,
                name,
                path,
            }
        })
        .collect();
    sort(&mut nodes);
    nodes
}

/// The nodes of one folder's `entries`, none with children read yet.
pub(crate) fn leaves(entries: Vec<FileEntry>) -> Vec<TreeNode> {
    let mut nodes: Vec<TreeNode> = entries
        .into_iter()
        .map(|entry| TreeNode {
            name: entry
                .path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            is_dir: entry.is_dir,
            ignored: entry.ignored,
            unread: entry.unread,
            path: entry.path,
            children: Vec::new(),
        })
        .collect();
    sort(&mut nodes);
    nodes
}

fn sort(nodes: &mut [TreeNode]) {
    nodes.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| natural(&a.name.to_lowercase(), &b.name.to_lowercase()))
    });
}

/// By letters, but by value where both have a number: `step9`, `step10`.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let (one, other) = (number(a), number(b));
        if !one.is_empty() && !other.is_empty() {
            let (value, against) = (one.trim_start_matches('0'), other.trim_start_matches('0'));
            let by_value = value.len().cmp(&against.len()).then(value.cmp(against));
            // `01` after `1`, so that no two names are the same.
            let order = by_value.then(one.len().cmp(&other.len()));
            if order.is_ne() {
                return order;
            }
            (a, b) = (&a[one.len()..], &b[other.len()..]);
            continue;
        }
        let (mut left, mut right) = (a.chars(), b.chars());
        let order = match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (one, other) => one.cmp(&other),
        };
        if order.is_ne() {
            return order;
        }
        (a, b) = (left.as_str(), right.as_str());
    }
}

/// The digits `text` starts with.
fn number(text: &str) -> &str {
    let end = text.find(|c: char| !c.is_ascii_digit());
    &text[..end.unwrap_or(text.len())]
}

#[cfg(test)]
mod tests {
    use super::build_tree;
    use crate::files::{FileEntry, FileList};
    use std::path::PathBuf;

    fn list(entries: &[(&str, bool)]) -> FileList {
        FileList {
            entries: entries
                .iter()
                .map(|(path, is_dir)| FileEntry {
                    path: PathBuf::from(path),
                    is_dir: *is_dir,
                    ignored: false,
                    unread: false,
                })
                .collect(),
            truncated: false,
        }
    }

    #[test]
    fn nests_and_sorts_directories_first() {
        let tree = build_tree(&list(&[
            ("README.md", false),
            ("src", true),
            ("src/main.rs", false),
            ("src/app", true),
            ("src/app/view.rs", false),
            ("Cargo.toml", false),
            ("assets", true),
        ]));
        let names: Vec<&str> = tree.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["assets", "src", "Cargo.toml", "README.md"]);
        let src = &tree[1];
        assert!(src.is_dir);
        let src_children: Vec<&str> = src.children.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(src_children, ["app", "main.rs"]);
        assert_eq!(
            src.children[0].children[0].path,
            PathBuf::from("src/app/view.rs")
        );
    }

    #[test]
    fn numbers_in_names_sort_by_their_value() {
        let names = [
            "step1", "step10", "Step2", "step20", "step9", "a10b2", "a10b1", "a01", "a1",
        ];
        let tree = build_tree(&list(&names.map(|name| (name, false))));
        let sorted: Vec<&str> = tree.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(
            sorted,
            [
                "a1", "a01", "a10b1", "a10b2", "step1", "Step2", "step9", "step10", "step20"
            ]
        );
    }

    #[test]
    fn infers_parent_directories_missing_from_list() {
        let tree = build_tree(&list(&[("a/b/c.txt", false)]));
        assert!(tree[0].is_dir);
        assert!(tree[0].children[0].is_dir);
        assert!(!tree[0].children[0].children[0].is_dir);
    }
}
