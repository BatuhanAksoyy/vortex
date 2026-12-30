//! What goes to and comes from the remote.

use std::{path::Path, process::Output, time::SystemTime};

use anyhow::Context as _;

use crate::{git, git_with, line, line_of};

/// There is no terminal to answer in, and git would wait for one forever
/// where Vortex was started from a shell.
const NO_TERMINAL: (&str, &str) = ("GIT_TERMINAL_PROMPT", "0");

/// Keeps the sign-in helpers from opening windows of their own.
const NO_WINDOWS: [(&str, &str); 3] = [
    NO_TERMINAL,
    ("SSH_ASKPASS_REQUIRE", "never"),
    ("GCM_INTERACTIVE", "never"),
];

/// Whose wish a fetch is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    ByUser,
    /// Now and then; it must not ask anything.
    ByItself,
}

/// Reads what is new on the remote, changing no branch of the user's.
///
/// # Errors
/// When the remote cannot be read, or `git` cannot run.
pub fn fetch(root: &Path, asked: Asked) -> anyhow::Result<()> {
    let variables: &[_] = match asked {
        Asked::ByUser => &[NO_TERMINAL],
        Asked::ByItself => &NO_WINDOWS,
    };
    git_with(root, &["fetch", "--quiet"], &[0], variables).map(drop)
}

/// Whether there is any remote to fetch from.
#[must_use]
pub fn has_remote(root: &Path) -> bool {
    git(root, &["remote"], &[0]).is_ok_and(|names| !names.stdout.is_empty())
}

/// When a remote was last read, by anyone; `None` if never.
#[must_use]
pub fn last_fetch(root: &Path) -> Option<SystemTime> {
    let path = line(root, "--git-common-dir").ok()?;
    let read = root.join(vortex_sys::native(&path)).join("FETCH_HEAD");
    read.metadata().ok()?.modified().ok()
}

/// Brings the commits of the branch `branch` tracks into it: as the user's
/// configuration says, else by merging.
///
/// # Errors
/// When the remote cannot be read, the changes not committed are in the
/// way, both sides changed the same lines, or `git` cannot run.
pub fn pull(root: &Path, branch: &str) -> anyhow::Result<()> {
    let mut args = vec!["pull", "--quiet", "--no-edit"];
    // With neither told, git refuses once both sides have commits.
    let keys = [
        "pull.rebase".to_owned(),
        "pull.ff".to_owned(),
        format!("branch.{branch}.rebase"),
    ];
    let told = |key: &String| {
        let read = git(root, &["config", "--get", key], &[0, 1]);
        read.is_ok_and(|read| !read.stdout.is_empty())
    };
    if !keys.iter().any(told) {
        args.push("--no-rebase");
    }
    let pulled = git_with(root, &args, &[0, 1], &[NO_TERMINAL])?;
    if pulled.status.success() {
        return Ok(());
    }
    let said = said(&pulled);
    if said.contains("CONFLICT") {
        return Err(anyhow::anyhow!(said))
            .context("Both sides changed the same lines. Resolve the conflicts, then commit.");
    }
    if said.contains("would be overwritten by") {
        return Err(anyhow::anyhow!(said))
            .context("Your changes are in the way. Commit or discard them, then pull again.");
    }
    Err(anyhow::anyhow!(said))
}

fn said(output: &Output) -> String {
    let said = [&output.stdout, &output.stderr].map(|text| String::from_utf8_lossy(text));
    said.join("\n").trim().to_owned()
}

/// Pushes the checked-out branch to the branch it tracks, whatever that is
/// called, or, with none, to a branch of the same name on `remote`, which it
/// then tracks. Where the user has git push elsewhere than it pulls from, it
/// goes there.
///
/// # Errors
/// When the remote refuses, or `git` cannot run or fails.
pub fn push(root: &Path, branch: &str, upstream: Option<&str>, remote: &str) -> anyhow::Result<()> {
    let tracked = upstream.and_then(|_| tracked(root, branch));
    let mut args = vec!["push", "--quiet"];
    match (&tracked, upstream) {
        (Some((remote, to)), _) => args.extend([remote.as_str(), to]),
        (None, Some(_)) => {}
        (None, None) => args.extend(["--set-upstream", remote, branch]),
    }
    let pushed = git_with(root, &args, &[0], &[NO_TERMINAL]);
    pushed.map(drop).map_err(|error| {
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

/// The remote `branch` tracks a branch of, and the refspec that pushes to
/// that one: on its own, git refuses once their names differ. `None` where
/// git is told where to push, or the branch tracked is one here.
fn tracked(root: &Path, branch: &str) -> Option<(String, String)> {
    let told = |key: &str| {
        let value = line_of(root, &["config", "--get", key]).ok()?;
        (!value.is_empty()).then_some(value)
    };
    let of_branch = |key: &str| told(&format!("branch.{branch}.{key}"));
    if of_branch("pushRemote").is_some() || told("remote.pushDefault").is_some() {
        return None;
    }
    let remote = of_branch("remote").filter(|remote| remote != ".")?;
    Some((remote, format!("HEAD:{}", of_branch("merge")?)))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{
        Ongoing, commit_paths, status,
        tests::{repository, run},
    };

    /// A repository and a colleague's clone of its remote.
    fn shared() -> [tempfile::TempDir; 3] {
        let ours = repository();
        let remote = tempfile::tempdir().expect("temp dir");
        run(remote.path(), &["init", "-q", "--bare", "-b", "main"]);
        let url = remote.path().to_string_lossy().into_owned();
        run(ours.path(), &["remote", "add", "origin", &url]);
        push(ours.path(), "main", None, "origin").expect("push");
        let theirs = tempfile::tempdir().expect("temp dir");
        run(theirs.path(), &["clone", "-q", &url, "."]);
        for (key, value) in [("user.name", "Ada"), ("user.email", "a@example.com")] {
            run(theirs.path(), &["config", key, value]);
        }
        [ours, theirs, remote]
    }

    fn write(folder: &tempfile::TempDir, text: &str) {
        fs::write(folder.path().join("kept.txt"), text).expect("write");
    }

    fn send(theirs: &tempfile::TempDir, text: &str) {
        write(theirs, text);
        commit_paths(theirs.path(), "Theirs", &[]).expect("commit");
        push(theirs.path(), "main", Some("origin/main"), "origin").expect("push");
    }

    #[test]
    fn what_others_pushed_is_seen_and_pulled() {
        let [ours, theirs, _remote] = shared();
        let root = ours.path();
        send(&theirs, "theirs\n");
        assert_eq!(status(root).expect("status").behind, 0);
        fetch(root, Asked::ByItself).expect("fetch");
        assert_eq!(status(root).expect("status").behind, 1);
        assert!(last_fetch(root).is_some());
        let seen = crate::log(root, 10).expect("log");
        assert_eq!(seen[0].refs, ["origin/main", "origin/HEAD"][..1]);
        // One's own commit beside it, so the two are merged.
        fs::write(root.join("own.txt"), "own\n").expect("write");
        commit_paths(root, "Ours", &[]).expect("commit");
        pull(root, "main").expect("pull");
        let after = status(root).expect("status");
        assert_eq!((after.behind, after.ahead), (0, 2));
        let text = fs::read_to_string(root.join("kept.txt")).expect("read");
        assert_eq!(text, "theirs\n");
    }

    #[test]
    fn a_branch_is_pushed_to_the_one_it_tracks_by_another_name() {
        let [ours, theirs, _remote] = shared();
        let root = ours.path();
        run(
            root,
            &["switch", "-q", "-c", "mine", "--track", "origin/main"],
        );
        write(&ours, "mine\n");
        commit_paths(root, "Mine", &[]).expect("commit");
        push(root, "mine", Some("origin/main"), "origin").expect("push");
        assert_eq!(status(root).expect("status").ahead, 0);
        pull(theirs.path(), "main").expect("pull");
        let text = fs::read_to_string(theirs.path().join("kept.txt")).expect("read");
        assert_eq!(text, "mine\n");
        // Told to push to a fork, it leaves the branch it tracks alone.
        let fork = tempfile::tempdir().expect("temp dir");
        run(fork.path(), &["init", "-q", "--bare"]);
        let url = fork.path().to_string_lossy().into_owned();
        run(root, &["remote", "add", "fork", &url]);
        run(root, &["config", "remote.pushDefault", "fork"]);
        write(&ours, "for the fork\n");
        commit_paths(root, "Fork", &[]).expect("commit");
        push(root, "mine", Some("origin/main"), "origin").expect("push");
        assert_eq!(status(root).expect("status").ahead, 1);
    }

    #[test]
    fn a_pull_in_the_way_of_changes_says_so() {
        let [ours, theirs, _remote] = shared();
        send(&theirs, "theirs\n");
        write(&ours, "not committed\n");
        let error = pull(ours.path(), "main").expect_err("in the way");
        assert!(error.to_string().starts_with("Your changes are in the way"));
        let text = fs::read_to_string(ours.path().join("kept.txt")).expect("read");
        assert_eq!(text, "not committed\n");
    }

    #[test]
    fn a_pull_that_clashes_can_be_taken_back() {
        let [ours, theirs, _remote] = shared();
        let root = ours.path();
        send(&theirs, "theirs\n");
        write(&ours, "ours\n");
        commit_paths(root, "Ours", &[]).expect("commit");
        let error = pull(root, "main").expect_err("both changed it");
        assert!(error.to_string().starts_with("Both sides changed"));
        let stopped = status(root).expect("status");
        assert_eq!(stopped.ongoing, Some(Ongoing::Merge));
        crate::abort(root, Ongoing::Merge).expect("abort");
        let after = status(root).expect("status");
        assert_eq!((after.ongoing, after.changes.len()), (None, 0));
        // The same, one commit set on top of the other.
        run(root, &["config", "pull.rebase", "true"]);
        pull(root, "main").expect_err("both changed it");
        let stopped = status(root).expect("status");
        assert_eq!(stopped.ongoing, Some(Ongoing::Rebase));
        write(&ours, "both\n");
        crate::stage(root, &stopped.changes).expect("resolve");
        crate::go_on(root, Ongoing::Rebase).expect("go on");
        let after = status(root).expect("status");
        assert_eq!((after.ongoing, after.ahead, after.behind), (None, 1, 0));
    }
}
