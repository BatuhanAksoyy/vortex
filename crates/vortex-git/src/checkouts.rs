//! The checkouts of one repository: which there are, and which belong
//! together.

use std::path::{Path, PathBuf};

use crate::{git, line, worktree::is_ours};

/// A checkout as `git worktree list` names it.
struct Checkout {
    path: PathBuf,
    /// `None` when it is on no branch.
    branch: Option<String>,
}

/// Every checkout of the repository `project` is in, itself too.
fn all(project: &Path) -> anyhow::Result<Vec<Checkout>> {
    let listed = git(project, &["worktree", "list", "--porcelain"], &[0])?;
    let listed = String::from_utf8_lossy(&listed.stdout);
    let checkouts = listed.split("\n\n").filter_map(|entry| {
        let field = |name| entry.lines().find_map(|line| line.strip_prefix(name));
        Some(Checkout {
            path: vortex_sys::native(field("worktree ")?),
            branch: field("branch refs/heads/").map(str::to_owned),
        })
    });
    Ok(checkouts.collect())
}

/// The other checkouts of the repository `project` is in, wherever they
/// are: the branch of each, or its folder's name, and the folder in it that
/// matches `project`.
///
/// # Errors
/// When `git` cannot run or `project` is not in a repository.
pub fn other_checkouts(project: &Path) -> anyhow::Result<Vec<(String, PathBuf)>> {
    let own = vortex_sys::native(&line(project, "--show-toplevel")?);
    let prefix = vortex_sys::native(&line(project, "--show-prefix")?);
    let others = all(project)?.into_iter().filter_map(|checkout| {
        let path = checkout.path;
        let folder = path.join(&prefix);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = checkout.branch.unwrap_or_else(|| name.into_owned());
        (path != own && folder.is_dir()).then_some((name, folder))
    });
    Ok(others.collect())
}

/// Whether `folder` is a checkout of the repository `project` is in: its
/// main checkout or any of its worktrees, a folder inside one too.
///
/// # Errors
/// When `git` cannot run.
pub fn same_repository(project: &Path, folder: &Path) -> anyhow::Result<bool> {
    let (Ok(ours), Ok(theirs)) = (common_dir(project), common_dir(folder)) else {
        return Ok(false);
    };
    Ok(vortex_sys::canonical(&ours)? == vortex_sys::canonical(&theirs)?)
}

/// The other checkouts of the repository `project` is in that lie inside
/// `project`, such as the worktrees an agent makes under it, each by its
/// top folder. Worktrees elsewhere, like Vortex's own for other chats, are
/// left out.
///
/// # Errors
/// When `git` cannot run or `project` is not in a repository.
pub fn nested_checkouts(project: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let inside = vortex_sys::canonical(project)?;
    let paths = all(project)?.into_iter().map(|checkout| checkout.path);
    let nested = paths.filter(|path| {
        // A worktree whose folder is gone is still listed until pruned.
        let found = vortex_sys::canonical(path).ok();
        found.is_some_and(|found| found != inside && found.starts_with(&inside))
    });
    Ok(nested.collect())
}

/// The worktrees Vortex made from the repository `project` is in and that
/// are still on disk, without the one `project` lies in: the branch of each,
/// and the folder in it that matches `project`.
///
/// # Errors
/// When `git` cannot run or `project` is not in a repository.
pub fn kept_worktrees(project: &Path) -> anyhow::Result<Vec<(String, PathBuf)>> {
    let own = vortex_sys::native(&line(project, "--show-toplevel")?);
    let prefix = vortex_sys::native(&line(project, "--show-prefix")?);
    let kept = all(project)?.into_iter().filter_map(|checkout| {
        let branch = checkout.branch.filter(|branch| is_ours(branch))?;
        let path = checkout.path;
        (path != own && path.exists()).then(|| (branch, path.join(&prefix)))
    });
    Ok(kept.collect())
}

/// The top folder of the main checkout of the repository `folder` is in.
///
/// # Errors
/// When `git` cannot run or `folder` is not in a repository.
pub fn main_folder(folder: &Path) -> anyhow::Result<PathBuf> {
    let common = common_dir(folder)?;
    Ok(common.parent().map_or(common.clone(), Path::to_path_buf))
}

/// The git folder every worktree of `folder`'s repository shares.
pub(crate) fn common_dir(folder: &Path) -> anyhow::Result<PathBuf> {
    let common = git(
        folder,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        &[0],
    )?;
    Ok(vortex_sys::native(
        String::from_utf8_lossy(&common.stdout).trim(),
    ))
}

#[cfg(test)]
mod tests {
    use crate::tests::repository;

    #[test]
    fn a_worktree_is_a_checkout_of_the_same_repository() {
        let dir = repository();
        let root = dir.path();
        std::fs::create_dir(root.join("sub")).expect("mkdir");
        let into = tempfile::tempdir().expect("temp dir");
        let path = into.path().join("four");
        let target = path.to_string_lossy();
        super::git(
            root,
            &["worktree", "add", "-q", "-b", "four", &target],
            &[0],
        )
        .expect("add");
        assert!(super::same_repository(&root.join("sub"), &path).expect("read"));
        assert!(super::same_repository(&path, root).expect("read"));
        let other = repository();
        assert!(!super::same_repository(root, other.path()).expect("read"));
        let outside = super::same_repository(root, into.path()).expect("read");
        assert!(!outside, "no repository");
    }

    #[test]
    fn only_the_worktrees_inside_the_project_are_nested_in_it() {
        let dir = repository();
        let root = dir.path();
        let add = |path: &std::path::Path, branch: &str| {
            let target = path.to_string_lossy();
            let args = ["worktree", "add", "-q", "-b", branch, &target];
            super::git(root, &args, &[0]).expect("add");
        };
        let inside = root.join(".claude/worktrees/fix");
        add(&inside, "fix");
        let elsewhere = tempfile::tempdir().expect("temp dir");
        add(&elsewhere.path().join("other"), "other");
        let gone = root.join("gone");
        add(&gone, "gone");
        std::fs::remove_dir_all(&gone).expect("remove");

        let nested = super::nested_checkouts(root).expect("read");
        let nested: Vec<_> = nested
            .iter()
            .map(|path| path.canonicalize().expect("real"))
            .collect();
        assert_eq!(nested, [inside.canonicalize().expect("real")]);
        assert_eq!(
            super::nested_checkouts(&inside).expect("read"),
            Vec::<std::path::PathBuf>::new()
        );
    }
}
