//! The git CLI, as Vortex reads it: the branch, what changed in the working
//! tree and the index, and each change's diff. It also stages, commits and
//! switches branches. Vortex runs the user's own `git`, so their
//! configuration applies.

mod branches;
mod checkouts;
mod checkpoint;
mod contents;
mod counts;
mod fingerprint;
mod graph;
mod lines;
mod log;
mod merge;
mod message;
mod ongoing;
mod parts;
mod remote;
mod starting;
mod status;
mod trouble;
mod worktree;
mod write;

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

use anyhow::{Context as _, bail};
use vortex_sys::NoConsole as _;

pub use branches::{Branch, branches, create_branch, remote_branches, switch};
pub use checkouts::{
    kept_worktrees, main_folder, nested_checkouts, other_checkouts, same_repository,
};
pub use checkpoint::{ChangedFile, Checkpoint, Checkpoints, Undone};
pub use contents::{Versions, versions, versions_in};
pub use counts::Counts;
pub use fingerprint::Fingerprint;
pub use graph::{Edge, GraphRow, graph};
pub use lines::{LineChange, LineKind, LineMap, base_text, line_changes, patch};
pub use log::{Commit, Stat, log, show, stat};
pub use merge::{conflict_markers, merge_texts};
pub use message::MessageRules;
pub use ongoing::{Ongoing, abort, go_on, prepared_message};
pub use parts::{FilePatch, Part, PartAct, Spot, Version, apply_part, discard};
pub use remote::{Asked, fetch, has_remote, last_fetch, pull, push};
pub use starting::{best_ignored, holds_secrets, ignore, init, is_ignored};
pub use status::{Area, Change, Kind, Status};
pub use trouble::{Trouble, repositories_below, trust};
pub use worktree::{
    Worktree, create_worktree, discard_worktree, main_checkout_of, merge_worktree,
    remove_unused_worktree, restore_worktree, worktree_of,
};
pub use write::{commit, commit_paths, stage, unstage};

/// A diff the parser can read whatever the user's `diff.*` settings are.
const PLAIN_DIFF: [&str; 7] = [
    "diff",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--find-renames",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// The top folder of the repository `folder` lies in.
///
/// # Errors
/// When `git` cannot run or `folder` is not in a repository.
pub fn top_folder(folder: &Path) -> anyhow::Result<PathBuf> {
    Ok(vortex_sys::native(&line(folder, "--show-toplevel")?))
}

/// The branch and every change in the repository `project` lies in.
///
/// # Errors
/// When `git` cannot run or `project` is not in a repository.
pub fn status(project: &Path) -> anyhow::Result<Status> {
    // Together, as each is a process of its own and this runs every few
    // seconds.
    let args = [
        "rev-parse",
        "--show-toplevel",
        "--absolute-git-dir",
        "--show-prefix",
    ];
    let folders = git(project, &args, &[0])?;
    let folders = String::from_utf8_lossy(&folders.stdout).into_owned();
    // The last is empty at the top.
    let mut folders = folders.lines().map(vortex_sys::native);
    let mut next = || folders.next().unwrap_or_default();
    let (root, git_dir, prefix) = (next(), next(), next());
    let args = [
        "status",
        "--porcelain=v1",
        "-z",
        "--branch",
        "--untracked-files=all",
    ];
    let output = git(&root, &args, &[0])?;
    let mut status = status::parse(&String::from_utf8_lossy(&output.stdout));
    status.counts = counts::read(&root, &status.changes)?;
    status.root = root;
    status.prefix = prefix;
    status.ongoing = Ongoing::of(&git_dir);
    Ok(status)
}

/// The patch of `change` in the repository at `root`, as `git diff` prints
/// it.
///
/// # Errors
/// When `git` cannot run or fails.
pub fn diff(root: &Path, change: &Change) -> anyhow::Result<String> {
    let path = change.path.to_string_lossy();
    let original = change.original.as_ref().map(|path| path.to_string_lossy());
    let mut args = PLAIN_DIFF.to_vec();
    let mut ok: &[i32] = &[0];
    match change.area {
        Area::Conflicted => args.push("HEAD"),
        Area::Staged => args.push("--cached"),
        Area::Unstaged => {}
        Area::Untracked => {
            args.push("--no-index");
            // It exits with 1 when the files differ, which they do.
            ok = &[0, 1];
        }
    }
    args.push("--");
    if change.area == Area::Untracked {
        args.push("/dev/null");
    }
    args.extend(original.as_deref());
    args.push(&path);
    let output = git(root, &args, ok)?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn line(project: &Path, option: &str) -> anyhow::Result<String> {
    line_of(project, &["rev-parse", option])
}

/// The one line `git` answers `args` with.
fn line_of(folder: &Path, args: &[&str]) -> anyhow::Result<String> {
    let output = git(folder, args, &[0])?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok(text.trim_end_matches(['\r', '\n']).to_owned())
}

/// Runs `git` in `folder`, accepting the exit codes in `ok`.
fn git(folder: &Path, args: &[&str], ok: &[i32]) -> anyhow::Result<Output> {
    git_with(folder, args, ok, &[])
}

/// The same with environment variables of its own.
fn git_with(
    folder: &Path,
    args: &[&str],
    ok: &[i32],
    variables: &[(&str, &str)],
) -> anyhow::Result<Output> {
    let output = Command::new("git")
        .no_console()
        // Without optional locks a read never takes `index.lock`, which
        // would make an agent's own `git` call in the checkout fail.
        .args(["--no-optional-locks", "--literal-pathspecs"])
        .args(args)
        .env("LC_ALL", "C")
        .envs(variables.iter().copied())
        .current_dir(folder)
        .output()
        .context("cannot run git")?;
    if output.status.code().is_some_and(|code| ok.contains(&code)) {
        return Ok(output);
    }
    // Some commands say on their output what stopped them.
    let said = [&output.stderr, &output.stdout].map(|text| String::from_utf8_lossy(text));
    let message = said
        .iter()
        .map(|text| text.trim())
        .find(|text| !text.is_empty());
    bail!("{}", message.unwrap_or("git failed and did not say why"))
}

#[cfg(test)]
mod apart_tests;
#[cfg(test)]
mod log_tests;
#[cfg(test)]
mod tests;
