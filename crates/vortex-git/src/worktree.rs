//! Worktrees Vortex makes for a chat, so its agent works on a branch of its
//! own beside the user's checkout. The branch it started from is kept in
//! the branch's own git config, which also marks the worktree as Vortex's,
//! and goes when the branch is deleted.

use std::path::{Path, PathBuf};

use anyhow::bail;

use crate::{Ongoing, checkouts::common_dir, git, line};

/// Before each worktree's branch name.
const BRANCH_PREFIX: &str = "vortex/";
/// The config key, under `branch.<name>`, that holds the base branch.
const BASE_KEY: &str = "vortexBase";
/// The same two from when Vortex was called Kiln, so its worktrees stay
/// known.
const OLD_BRANCH_PREFIX: &str = "kiln/";
const OLD_BASE_KEY: &str = "kilnBase";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worktree {
    /// The worktree's top folder.
    pub path: PathBuf,
    pub branch: String,
    /// The branch it started from, which it merges back into.
    pub base: String,
    /// The top folder of the checkout it was made from.
    pub main: PathBuf,
}

/// Makes a worktree of the repository `project` is in, at `path`, on a new
/// branch `vortex/<name>` from `start`, a branch here or on a remote; with
/// none, from the one checked out there. Returns it and the folder in it
/// that matches `project`.
///
/// # Errors
/// When there is no branch to start from, the new one or the folder
/// exists, or `git` fails.
pub fn create_worktree(
    project: &Path,
    path: &Path,
    name: &str,
    start: Option<&str>,
) -> anyhow::Result<(Worktree, PathBuf)> {
    let main = vortex_sys::native(&line(project, "--show-toplevel")?);
    let prefix = vortex_sys::native(&line(project, "--show-prefix")?);
    let base = match (start, current_branch(&main)) {
        (Some(start), _) => start.to_owned(),
        (None, Ok(current)) => current,
        (None, Err(_)) => bail!("Check out a branch first; a worktree starts from one."),
    };
    let branch = format!("{BRANCH_PREFIX}{name}");
    let target = path.to_string_lossy();
    git(
        &main,
        &[
            "worktree",
            "add",
            "--quiet",
            // It goes into its base by a merge, not by a push to it.
            "--no-track",
            "-b",
            &branch,
            &target,
            &base,
        ],
        &[0],
    )?;
    keep_base(&main, &branch, &base)?;
    let folder = path.join(prefix);
    let worktree = Worktree {
        path: path.to_path_buf(),
        branch,
        base,
        main,
    };
    Ok((worktree, folder))
}

/// Makes `worktree`, which was taken away, again where it was: on its branch
/// if that is still there, or a new one of its name from its base.
///
/// # Errors
/// When its folder is there, the branch is checked out elsewhere or `git`
/// fails.
pub fn restore_worktree(worktree: &Worktree) -> anyhow::Result<()> {
    let (main, branch) = (&worktree.main, worktree.branch.as_str());
    let path = worktree.path.to_string_lossy();
    let mut args = vec!["worktree", "add", "--quiet"];
    if is_there(main, &format!("refs/heads/{branch}")) {
        args.extend([&*path, branch]);
        return git(main, &args, &[0]).map(drop);
    }
    // The branch it started from may be gone by now too.
    let base = if is_there(main, &worktree.base) {
        worktree.base.clone()
    } else {
        current_branch(main)?
    };
    args.extend(["--no-track", "-b", branch, &*path, base.as_str()]);
    git(main, &args, &[0])?;
    keep_base(main, branch, &base)
}

fn is_there(main: &Path, commit: &str) -> bool {
    let commit = format!("{commit}^{{commit}}");
    git(main, &["rev-parse", "--verify", "--quiet", &commit], &[0]).is_ok()
}

fn keep_base(main: &Path, branch: &str, base: &str) -> anyhow::Result<()> {
    let key = base_key(branch).unwrap_or(BASE_KEY);
    let key = format!("branch.{branch}.{key}");
    git(main, &["config", &key, base], &[0]).map(drop)
}

/// The config key that holds the base of `branch`; `None` for one that is
/// not Vortex's.
fn base_key(branch: &str) -> Option<&'static str> {
    let keys = [(BRANCH_PREFIX, BASE_KEY), (OLD_BRANCH_PREFIX, OLD_BASE_KEY)];
    let mut keys = keys.iter();
    let found = keys.find(|(prefix, _)| branch.starts_with(prefix));
    found.map(|(_, key)| *key)
}

/// The top folder of the checkout the Vortex worktree at `path` was made
/// from; `None` for any other folder. Reads git's own files and starts no
/// process, so it may be asked while a window opens.
#[must_use]
pub fn main_checkout_of(path: &Path) -> Option<PathBuf> {
    // A linked worktree's `.git` is a file that names its folder in the main
    // checkout: `gitdir: <main>/.git/worktrees/<name>`.
    let pointer = std::fs::read_to_string(path.join(".git")).ok()?;
    let git_dir = path.join(vortex_sys::native(pointer.strip_prefix("gitdir:")?.trim()));
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let branch = head.trim().strip_prefix("ref: refs/heads/")?;
    let main = git_dir.ancestors().nth(3).map(Path::to_path_buf);
    main.filter(|_| is_ours(branch))
}

/// Whether Vortex made `branch` for a worktree, by its name.
pub(crate) fn is_ours(branch: &str) -> bool {
    base_key(branch).is_some()
}

/// The Vortex worktree `folder` lies in; `None` for any other folder.
///
/// # Errors
/// When `git` cannot run.
pub fn worktree_of(folder: &Path) -> anyhow::Result<Option<Worktree>> {
    let Ok(path) = line(folder, "--show-toplevel") else {
        return Ok(None);
    };
    let path = vortex_sys::native(&path);
    let git_dir = vortex_sys::native(&line(&path, "--absolute-git-dir")?);
    let common = common_dir(&path)?;
    // The main checkout's git folder is the common one; a linked
    // worktree's is a folder inside it.
    let Some(main) = common.parent().filter(|_| git_dir != common) else {
        return Ok(None);
    };
    let main = main.to_path_buf();
    let Ok(branch) = current_branch(&path) else {
        return Ok(None);
    };
    let Some(key) = base_key(&branch) else {
        return Ok(None);
    };
    let key = format!("branch.{branch}.{key}");
    let base = git(&path, &["config", "--get", &key], &[0, 1])?;
    let base = String::from_utf8_lossy(&base.stdout).trim().to_owned();
    if base.is_empty() {
        return Ok(None);
    }
    Ok(Some(Worktree {
        path,
        branch,
        base,
        main,
    }))
}

/// Merges the worktree's branch into its base in the main checkout, then
/// takes the worktree and its branch away.
///
/// # Errors
/// When the worktree has changes not committed, the main checkout is on
/// another branch or in the middle of something, the merge conflicts (and
/// is undone), or `git` fails.
pub fn merge_worktree(worktree: &Worktree) -> anyhow::Result<()> {
    if !crate::status(&worktree.path)?.changes.is_empty() {
        bail!("Commit or discard the worktree's changes first.");
    }
    let on = current_branch(&worktree.main).unwrap_or_default();
    let base = local_base(worktree);
    if on != base {
        bail!(
            "{} has {on} checked out; check out {base} there to merge into it.",
            worktree.main.display(),
        );
    }
    // Taking this merge back would take back the user's own as well.
    let git_dir = vortex_sys::native(&line(&worktree.main, "--absolute-git-dir")?);
    if let Some(ongoing) = Ongoing::of(&git_dir) {
        let doing = ongoing.command();
        bail!(
            "A {doing} is under way in {}. Finish or cancel it first.",
            worktree.main.display()
        );
    }
    let merged = git(
        &worktree.main,
        &["merge", "--no-edit", "--quiet", &worktree.branch],
        &[0],
    );
    if let Err(error) = merged {
        let clashing = conflicted(&worktree.main);
        let _ = git(&worktree.main, &["merge", "--abort"], &[0, 128]);
        if clashing.is_empty() {
            bail!("The merge did not go through, so it was undone: {error:#}");
        }
        let base = &worktree.base;
        bail!(
            "This session and {base} changed the same places in {clashing}, so the merge was \
             undone. Ask the agent to merge {base} into its branch, then merge again."
        );
    }
    remove(worktree, false)
}

/// The files a merge under way in `folder` left in conflict, as a list.
fn conflicted(folder: &Path) -> String {
    let args = ["diff", "--name-only", "--diff-filter=U", "-z"];
    let names = git(folder, &args, &[0]).map_or_default(|output| output.stdout);
    let names = String::from_utf8_lossy(&names).into_owned();
    let names = names.split('\0').filter(|name| !name.is_empty());
    names.collect::<Vec<_>>().join(", ")
}

/// Takes the worktree and its branch away, with whatever is on them.
///
/// # Errors
/// When `git` fails.
pub fn discard_worktree(worktree: &Worktree) -> anyhow::Result<()> {
    remove(worktree, true)
}

/// The branch the worktree merges into: for one started from a remote's, the
/// user's own of that name.
fn local_base(worktree: &Worktree) -> &str {
    let base = worktree.base.as_str();
    let own = format!("refs/heads/{base}");
    let args = ["show-ref", "--verify", "--quiet", &own];
    let own = git(&worktree.main, &args, &[0]).is_ok();
    let named = base.split_once('/').filter(|_| !own);
    named.map_or(base, |(_, name)| name)
}

/// Takes the worktree and its branch away when nothing was done on them:
/// no change in its folder, not even a new file, and no commit its base
/// lacks. Returns whether they went.
///
/// # Errors
/// When `git` fails.
pub fn remove_unused_worktree(worktree: &Worktree) -> anyhow::Result<bool> {
    if !worktree.path.exists() || !crate::status(&worktree.path)?.changes.is_empty() {
        return Ok(false);
    }
    let range = format!("{}..{}", worktree.base, worktree.branch);
    let ahead = git(&worktree.main, &["rev-list", "--count", &range], &[0])?;
    if String::from_utf8_lossy(&ahead.stdout).trim() != "0" {
        return Ok(false);
    }
    // Without --force git itself refuses a worktree that holds work. The
    // branch has nothing its base lacks, though `-d` would also want it
    // merged into whatever the main checkout has checked out.
    let path = worktree.path.to_string_lossy();
    git(&worktree.main, &["worktree", "remove", &path], &[0])?;
    git(&worktree.main, &["branch", "-D", &worktree.branch], &[0])?;
    Ok(true)
}

fn remove(worktree: &Worktree, force: bool) -> anyhow::Result<()> {
    let path = worktree.path.to_string_lossy();
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(&path);
    git(&worktree.main, &args, &[0])?;
    let delete = if force { "-D" } else { "-d" };
    git(&worktree.main, &["branch", delete, &worktree.branch], &[0]).map(drop)
}

fn current_branch(root: &Path) -> anyhow::Result<String> {
    let output = git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"], &[0])?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use crate::tests::repository;

    #[test]
    fn a_worktree_taken_away_is_made_again_where_it_was() {
        let dir = repository();
        let into = tempfile::tempdir().expect("temp dir");
        let path = into.path().join("back");
        let (made, _) = super::create_worktree(dir.path(), &path, "back", None).expect("create");
        assert!(super::remove_unused_worktree(&made).expect("remove"));
        assert!(!path.exists());
        super::restore_worktree(&made).expect("restore");
        let found = super::worktree_of(&path).expect("read").expect("there");
        assert_eq!((&found.branch, &found.base), (&made.branch, &made.base));

        super::discard_worktree(&made).expect("discard");
        let gone = super::Worktree {
            base: "gone".to_owned(),
            ..made
        };
        super::restore_worktree(&gone).expect("restore");
        let found = super::worktree_of(&path).expect("read").expect("there");
        assert_eq!(
            found.base, "main",
            "what is checked out, once the base went"
        );
    }

    #[test]
    fn a_worktree_can_start_from_a_remotes_branch() {
        let dir = repository();
        let root = dir.path();
        let run = |args: &[&str]| drop(super::git(root, args, &[0]).expect("git"));
        run(&["switch", "-q", "-c", "feature"]);
        std::fs::write(root.join("kept.txt"), "feature\n").expect("write");
        run(&["commit", "-qam", "Feature"]);
        run(&["update-ref", "refs/remotes/origin/feature", "HEAD"]);
        run(&["switch", "-q", "main"]);
        run(&["branch", "-q", "-D", "feature"]);
        let into = tempfile::tempdir().expect("temp dir");
        let path = into.path().join("look");
        let start = Some("origin/feature");
        let (made, folder) = super::create_worktree(root, &path, "look", start).expect("create");
        assert_eq!(made.base, "origin/feature");
        assert_eq!(super::local_base(&made), "feature");
        let text = std::fs::read_to_string(folder.join("kept.txt")).expect("read");
        assert_eq!(text, "feature\n");
        let known = crate::remote_branches(root).expect("read");
        assert_eq!(known, ["origin/feature"]);
        let others = crate::other_checkouts(root).expect("read");
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].0, "vortex/look");
        assert!(super::remove_unused_worktree(&made).expect("remove"));
    }
}
