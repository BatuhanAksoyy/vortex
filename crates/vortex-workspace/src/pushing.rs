//! Pushing a project's branch as `git.push` allows: by hand from the Git
//! page, and on Vortex's own after a commit or as a chat ends when the policy
//! asks for it. A protected branch is pushed only once the user confirms,
//! so never on Vortex's own.

use std::path::{Path, PathBuf};

use gpui_kit::{
    App, AppContext as _, Window,
    component::{WindowExt as _, notification::Notification},
};
use vortex_settings::{PushPolicy, PushSettings};

pub(crate) fn is_protected(branch: &str, push: &PushSettings) -> bool {
    push.protected.iter().any(|name| name == branch)
}

/// `push` when its policy is `when`.
pub(crate) fn wanted(when: PushPolicy, push: &PushSettings) -> Option<PushSettings> {
    (push.policy == when).then(|| push.clone())
}

/// Pushes the branch `project` is on, unless it is protected or has
/// nothing to push. Blocks; run it off the main thread.
///
/// # Errors
/// When `git` cannot read the repository or the push fails.
pub(crate) fn push_unattended(project: &Path, push: &PushSettings) -> anyhow::Result<()> {
    let status = vortex_git::status(project)?;
    let Some(branch) = status.branch.as_deref() else {
        return Ok(());
    };
    let tracked = status.upstream.is_some();
    if is_protected(branch, push) || (tracked && status.ahead == 0) {
        return Ok(());
    }
    vortex_git::push(
        &status.root,
        branch,
        status.upstream.as_deref(),
        &push.remote,
    )
}

/// Pushes in the background, as [`push_unattended`] does. The user takes
/// the work for sent, so a push that fails says so until it is closed.
pub(crate) fn push_in_background(
    project: PathBuf,
    push: PushSettings,
    window: &Window,
    cx: &mut App,
) {
    let pushed = cx.background_spawn(async move { push_unattended(&project, &push) });
    window
        .spawn(cx, async move |cx| {
            let Err(error) = pushed.await else {
                return;
            };
            log::warn!("cannot push: {error:#}");
            let said = Notification::error(format!("Committed, but not pushed. {error}"));
            let _ = cx.update(|window, cx| {
                window.push_notification(said.autohide(false), cx);
            });
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use std::{path::Path, process::Command};

    use vortex_settings::{PushPolicy, PushSettings};

    use super::push_unattended;

    fn git(root: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .expect("git");
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    #[test]
    fn vortex_pushes_on_its_own_only_to_unprotected_branches() {
        let (repo, remote) = (
            tempfile::tempdir().expect("dir"),
            tempfile::tempdir().expect("dir"),
        );
        let root = repo.path();
        git(remote.path(), &["init", "-q", "--bare"]);
        git(root, &["init", "-q", "-b", "main"]);
        git(
            root,
            &[
                "-c",
                "user.name=K",
                "-c",
                "user.email=k@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "start",
            ],
        );
        git(
            root,
            &["remote", "add", "origin", &remote.path().to_string_lossy()],
        );
        let push = PushSettings {
            policy: PushPolicy::AfterCommit,
            protected: vec!["main".into()],
            remote: "origin".into(),
        };
        push_unattended(root, &push).expect("skipped");
        assert_eq!(
            git(remote.path(), &["branch", "--list"]),
            "",
            "main is protected"
        );
        git(root, &["switch", "-q", "-c", "work"]);
        push_unattended(root, &push).expect("pushed");
        assert_eq!(git(remote.path(), &["branch", "--list"]), "work");
    }
}
