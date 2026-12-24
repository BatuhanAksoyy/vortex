//! What the Git page says when git does not do as asked, before it is asked
//! for something that would lose work, and in a folder without git.

use std::{path::Path, process::Command, time::Duration};

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext};

use super::super::project::*;

const WAIT: Duration = Duration::from_secs(5);

async fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.wait_for(window, WAIT, move |window, _| window.try_find(id).is_some())
        .await;
}

async fn git_page(cx: &mut TestAppContext, root: &Path) -> AnyWindowHandle {
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    shown(cx, window, "git-branch").await;
    window
}

fn staged(root: &Path) -> bool {
    let status = Command::new("git")
        .args(["diff", "--name-only", "--diff-filter=U"])
        .current_dir(root)
        .output()
        .expect("git diff");
    status.stdout.is_empty()
}

#[gpui_kit::test]
async fn a_file_with_conflicts_in_it_is_asked_about(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "start"]);
    git(root, &["switch", "-q", "-c", "other"]);
    std::fs::write(root.join("README.md"), "theirs\n").expect("write");
    git(root, &["commit", "-qam", "theirs"]);
    git(root, &["switch", "-q", "main"]);
    std::fs::write(root.join("README.md"), "ours\n").expect("write");
    git(root, &["commit", "-qam", "ours"]);
    let merge = Command::new("git")
        .args(["-c", "user.name=V", "-c", "user.email=v@example.com"])
        .args(["merge", "-q", "other"])
        .current_dir(root)
        .output()
        .expect("git merge");
    assert!(!merge.status.success(), "it conflicts");

    let window = git_page(cx, root).await;
    click(cx, window, "git-stage-conflicted-README.md");
    assert!(has(cx, window, "cancel"), "it asks");
    click(cx, window, "cancel");
    assert!(!staged(root), "nothing is staged");
    std::fs::write(root.join("README.md"), "both\n").expect("write");
    click(cx, window, "git-stage-conflicted-README.md");
    assert!(!has(cx, window, "cancel"), "resolved, it asks nothing");
    let root = root.to_path_buf();
    cx.wait_for(window, WAIT, move |_, _| staged(&root)).await;
}

#[gpui_kit::test]
async fn a_push_that_is_refused_says_why_and_can_be_dismissed(cx: &mut TestAppContext) {
    let dir = changed_project();
    let root = dir.path();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (remote, other) = (elsewhere.path().join("r.git"), elsewhere.path().join("o"));
    let (remote_at, other_at) = (remote.to_string_lossy(), other.to_string_lossy());
    git(root, &["init", "-q", "--bare", "-b", "main", &remote_at]);
    git(root, &["remote", "add", "origin", &remote_at]);
    git(root, &["push", "-q", "-u", "origin", "main"]);
    git(root, &["clone", "-q", &remote_at, &other_at]);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "Theirs"]);
    git(&other, &["push", "-q"]);
    git(root, &["commit", "-q", "--allow-empty", "-m", "Mine"]);
    git(root, &["fetch", "-q"]);

    let window = git_page(cx, root).await;
    click(cx, window, "git-push");
    click_label(cx, window, "Push");
    shown(cx, window, "git-write-error").await;
    let (label, height, rows) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let error = window.find("git-write-error");
            let label = error.label().unwrap_or_default().to_string();
            let rows = window.try_find("git-change-unstaged-README.md").is_some();
            (label, error.bounds().size.height, rows)
        })
        .expect("window");
    let first = label.lines().next();
    assert_eq!(
        first,
        Some("origin/main has newer commits. Pull them first.")
    );
    assert!(height <= gpui_kit::px(100.), "{height:?} leaves the list");
    assert!(rows, "which is still there");
    click(cx, window, "git-write-error-close");
    assert!(!has(cx, window, "git-write-error"));
}

#[gpui_kit::test]
async fn a_folder_without_git_can_be_made_a_repository(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    shown(cx, window, "git-init").await;
    assert!(!has(cx, window, "git-branch"), "there is no branch");
    assert!(!has(cx, window, "git-history"), "and no history");
    click(cx, window, "git-init");
    shown(cx, window, "git-change-untracked-README.md").await;
    assert!(dir.path().join(".git").exists());
}
