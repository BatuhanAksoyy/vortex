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
    git_on(root, &["add", "--all"], &paths(changes))
}

/// Takes `changes` out of the index, keeping them in the working tree.
///
/// # Errors
/// When `git` cannot run or fails.
pub fn unstage(root: &Path, changes: &[Change]) -> anyhow::Result<()> {
    // `reset` also works before the first commit, where `restore` has no
    // HEAD to restore from.
    git_on(root, &["reset", "--quiet"], &paths(changes))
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
    let add = ["add", "--all"];
    if paths.is_empty() {
        git(project, &add, &[0])?;
        return commit_with(project, message, &[]);
    }
    // `git add` refuses a path that is neither on disk nor in the index, as
    // a renamed file's old name; the commit takes a removal by itself.
    let on_disk = |path: &&String| project.join(path).symlink_metadata().is_ok();
    let there: Vec<&String> = paths.iter().filter(on_disk).collect();
    if !there.is_empty() {
        git_on(project, &add, &there)?;
    }
    // The message goes over the one standard input there is.
    let mut only = tempfile::NamedTempFile::new()?;
    only.write_all(paths.join("\0").as_bytes())?;
    let from = format!("--pathspec-from-file={}", only.path().display());
    commit_with(project, message, &[&from, "--pathspec-file-nul"])
}

/// Runs a `git` command on `paths`, which it reads: a command line has room
/// for only so many.
pub(crate) fn git_on(
    root: &Path,
    args: &[&str],
    paths: &[impl std::borrow::Borrow<String>],
) -> anyhow::Result<()> {
    let args = [args, &["--pathspec-from-file=-", "--pathspec-file-nul"]].concat();
    let paths: Vec<&str> = paths.iter().map(|path| path.borrow().as_str()).collect();
    git_fed(root, &args, paths.join("\0").as_bytes()).map(drop)
}

fn commit_with(root: &Path, message: &str, extra: &[&str]) -> anyhow::Result<String> {
    // A line that starts with `#` is the user's own: no editor put comments
    // in here.
    let mut args = vec!["commit", "--quiet", "--file=-", "--cleanup=whitespace"];
    args.extend(extra);
    git_fed(root, &args, message.as_bytes())?;
    let head = git(root, &["rev-parse", "HEAD"], &[0])?;
    Ok(String::from_utf8_lossy(&head.stdout).trim().to_owned())
}

/// Runs `git`, which reads `input`.
pub(crate) fn git_fed(root: &Path, args: &[&str], input: &[u8]) -> anyhow::Result<Output> {
    git_fed_with(root, args, input, &[])
}

/// The same with environment variables of its own.
pub(crate) fn git_fed_with(
    root: &Path,
    args: &[&str],
    input: &[u8],
    variables: &[(&str, &str)],
) -> anyhow::Result<Output> {
    let mut child = Command::new("git")
        .no_console()
        .arg("--literal-pathspecs")
        .args(args)
        .env("LC_ALL", "C")
        .envs(variables.iter().copied())
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot run git")?;
    let mut stdin = child.stdin.take().context("cannot write to git")?;
    let written = stdin.write_all(input);
    drop(stdin);
    let output = child.wait_with_output().context("cannot run git")?;
    if output.status.success() {
        written.context("cannot write to git")?;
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
