//! What Vortex changes in a repository: the index and new commits. Each runs
//! the user's own `git`, so their hooks and identity apply.

use std::{
    io::Write as _,
    path::Path,
    process::{Command, Output, Stdio},
};
use vortex_sys::NoConsole as _;

use anyhow::{Context as _, bail};

use crate::{Area, Change, git};

/// Stages `changes` as they are in the working tree, removals too.
///
/// # Errors
/// When `git` cannot run or fails.
pub fn stage(root: &Path, changes: &[Change]) -> anyhow::Result<()> {
    let mut args = vec!["add", "--all", "--"];
    let paths = paths(changes);
    args.extend(paths.iter().map(String::as_str));
    git(root, &args, &[0]).map(drop)
}

/// Takes `changes` out of the index, keeping them in the working tree.
///
/// # Errors
/// When `git` cannot run or fails.
pub fn unstage(root: &Path, changes: &[Change]) -> anyhow::Result<()> {
    // `reset` also works before the first commit, where `restore` has no
    // HEAD to restore from.
    let mut args = vec!["reset", "--quiet", "--"];
    let paths = paths(changes);
    args.extend(paths.iter().map(String::as_str));
    git(root, &args, &[0]).map(drop)
}

/// Commits what is staged with `message`, returning the new commit's id.
///
/// # Errors
/// When nothing is staged, a hook refuses, or `git` cannot run.
pub fn commit(root: &Path, message: &str) -> anyhow::Result<String> {
    commit_with(root, message, &[])
}

/// Commits `paths` as they are in the working tree, new files too, or every
/// change when `paths` is empty. Relative paths are from `project`, which
/// may be a folder inside the repository. What else is staged stays staged.
///
/// # Errors
/// When there is nothing to commit, a hook refuses, or `git` cannot run.
pub fn commit_paths(project: &Path, message: &str, paths: &[String]) -> anyhow::Result<String> {
    // Without paths, `add --all` takes the whole repository, not only what
    // is below `project`.
    let mut add = vec!["add", "--all"];
    if paths.is_empty() {
        git(project, &add, &[0])?;
        return commit_with(project, message, &[]);
    }
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let mut known: Vec<&str> = Vec::new();
    for path in &paths {
        if !is_gone(project, path)? {
            known.push(path);
        }
    }
    if !known.is_empty() {
        add.push("--");
        add.extend(known);
        git(project, &add, &[0])?;
    }
    let mut only = vec!["--"];
    only.extend(paths);
    commit_with(project, message, &only)
}

/// Whether `path` is on disk no more and its removal is staged, as with a
/// renamed file's old name. `git add` refuses such a path.
fn is_gone(project: &Path, path: &str) -> anyhow::Result<bool> {
    if project.join(path).symlink_metadata().is_ok() {
        return Ok(false);
    }
    let staged = git(project, &["ls-files", "--", path], &[0])?;
    Ok(staged.stdout.is_empty())
}

fn commit_with(root: &Path, message: &str, extra: &[&str]) -> anyhow::Result<String> {
    let mut args = vec!["commit", "--quiet", "--file=-", "--cleanup=strip"];
    args.extend(extra);
    git_fed(root, &args, message.as_bytes())?;
    let head = git(root, &["rev-parse", "HEAD"], &[0])?;
    Ok(String::from_utf8_lossy(&head.stdout).trim().to_owned())
}

/// Runs `git`, which reads `input`.
pub(crate) fn git_fed(root: &Path, args: &[&str], input: &[u8]) -> anyhow::Result<Output> {
    let mut child = Command::new("git")
        .no_console()
        .arg("--literal-pathspecs")
        .args(args)
        .env("LC_ALL", "C")
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot run git")?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input).context("cannot write to git")?;
    }
    let output = child.wait_with_output().context("cannot run git")?;
    if output.status.success() {
        return Ok(output);
    }
    // Hooks often explain a refusal on stdout.
    let said = [&output.stderr, &output.stdout].map(|bytes| String::from_utf8_lossy(bytes));
    let said: Vec<&str> = said
        .iter()
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .collect();
    bail!("{}", said.join("\n"))
}

/// Pushes the checked-out branch to the branch it tracks, or, with none,
/// to a branch of the same name on `remote`, which it then tracks.
///
/// # Errors
/// When the remote refuses, or `git` cannot run or fails.
pub fn push(root: &Path, branch: &str, upstream: Option<&str>, remote: &str) -> anyhow::Result<()> {
    let output = match upstream {
        Some(_) => git(root, &["push", "--quiet"], &[0]),
        None => git(
            root,
            &["push", "--quiet", "--set-upstream", remote, branch],
            &[0],
        ),
    };
    output.map(drop).map_err(|error| {
        let refused = error.to_string();
        // git's own names for the two ways a branch is behind its remote's.
        if refused.contains("(fetch first)") || refused.contains("(non-fast-forward)") {
            let there = upstream.map_or_else(|| format!("{remote}/{branch}"), str::to_owned);
            error.context(format!("{there} has newer commits. Pull them first."))
        } else {
            error
        }
    })
}

/// Makes `folder` a repository of its own, with nothing committed yet.
///
/// # Errors
/// When `git` cannot run or fails.
pub fn init(folder: &Path) -> anyhow::Result<()> {
    git(folder, &["init", "--quiet"], &[0]).map(drop)
}

/// The paths a change touches, where a staged rename came from as well.
pub(crate) fn paths(changes: &[Change]) -> Vec<String> {
    let mut paths = Vec::new();
    for change in changes {
        if change.area == Area::Staged {
            paths.extend(
                change
                    .original
                    .iter()
                    .map(|path| path.to_string_lossy().into_owned()),
            );
        }
        paths.push(change.path.to_string_lossy().into_owned());
    }
    paths
}
