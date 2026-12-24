//! What waits on either side of a branch and its remote, folders with
//! several repositories, and git that cannot read one.

use std::{path::Path, time::Duration};

use gpui_kit::test::{TestAppContextExt as _, TestQueryExt as _, TestWindowExt as _};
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

fn label(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> String {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find(id).label().unwrap_or_default().to_string()
    })
    .expect("window")
}

/// A project on `work`, its remote and a colleague's clone, who pushed
/// `theirs.txt`.
fn shared(elsewhere: &Path) -> tempfile::TempDir {
    let dir = changed_project();
    let root = dir.path();
    git(root, &["config", "user.name", "Vortex"]);
    git(root, &["config", "user.email", "vortex@example.com"]);
    git(root, &["switch", "-q", "-c", "work"]);
    git(root, &["commit", "-qam", "Start work"]);
    let (remote, other) = (elsewhere.join("r.git"), elsewhere.join("o"));
    let (remote_at, other_at) = (remote.to_string_lossy(), other.to_string_lossy());
    git(root, &["init", "-q", "--bare", "-b", "work", &remote_at]);
    git(root, &["remote", "add", "origin", &remote_at]);
    git(root, &["push", "-q", "-u", "origin", "work"]);
    git(root, &["clone", "-q", &remote_at, &other_at]);
    std::fs::write(other.join("theirs.txt"), "theirs\n").expect("write");
    git(&other, &["add", "."]);
    git(&other, &["commit", "-q", "-m", "Theirs"]);
    git(&other, &["push", "-q"]);
    dir
}

#[gpui_kit::test]
async fn commits_of_others_are_fetched_seen_and_pulled(cx: &mut TestAppContext) {
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let dir = shared(elsewhere.path());
    let root = dir.path();
    let window = git_page(cx, root).await;
    shown(cx, window, "git-fetch").await;
    assert!(!has(cx, window, "git-distance"), "both sides look the same");
    click(cx, window, "git-fetch");
    shown(cx, window, "git-pull").await;
    assert_eq!(label(cx, window, "git-distance"), "1 commit to pull");
    cx.wait_for(window, WAIT, |window, _| {
        window.try_find_by_label("Theirs").is_some()
    })
    .await;
    git(root, &["commit", "-q", "--allow-empty", "-m", "Mine"]);
    click(cx, window, "git-refresh");
    shown(cx, window, "git-sync").await;
    assert_eq!(
        label(cx, window, "git-distance"),
        "1 commit to pull, 1 to push"
    );
    click(cx, window, "git-sync");
    cx.wait_for(window, WAIT, |window, _| {
        window.try_find("git-distance").is_none()
    })
    .await;
    assert!(root.join("theirs.txt").exists(), "pulled");
    let other = elsewhere.path().join("o");
    git(&other, &["pull", "-q"]);
    let log = std::process::Command::new("git")
        .args(["log", "--format=%s"])
        .current_dir(&other)
        .output()
        .expect("git log");
    let log = String::from_utf8_lossy(&log.stdout).into_owned();
    assert!(log.contains("Mine"), "pushed: {log}");
}

#[gpui_kit::test]
async fn a_pull_that_clashes_can_be_aborted(cx: &mut TestAppContext) {
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let dir = shared(elsewhere.path());
    let root = dir.path();
    std::fs::write(root.join("theirs.txt"), "mine\n").expect("write");
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "Mine"]);
    git(root, &["fetch", "-q"]);
    let window = git_page(cx, root).await;
    shown(cx, window, "git-sync").await;
    click(cx, window, "git-sync");
    shown(cx, window, "git-ongoing").await;
    assert!(has(cx, window, "git-change-conflicted-theirs.txt"));
    let said = label(cx, window, "git-write-error");
    assert!(
        said.starts_with("Both sides changed the same lines."),
        "{said}"
    );
    click(cx, window, "git-abort");
    click(cx, window, "ok");
    cx.wait_for(window, WAIT, |window, _| {
        window.try_find("git-ongoing").is_none()
    })
    .await;
    let text = std::fs::read_to_string(root.join("theirs.txt")).expect("read");
    assert_eq!(text, "mine\n");
}

#[gpui_kit::test]
async fn repositories_below_the_folder_are_picked_from(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in ["api", "web"] {
        let root = dir.path().join(name);
        std::fs::create_dir(&root).expect("mkdir");
        git(&root, &["init", "-q", "-b", &format!("{name}-main")]);
        std::fs::write(root.join(format!("{name}.txt")), "a\n").expect("write");
        git(&root, &["add", "."]);
        git(&root, &["commit", "-q", "-m", "start"]);
    }
    std::fs::write(dir.path().join("web/web.txt"), "b\n").expect("write");
    let window = git_page(cx, dir.path()).await;
    // The one with work in it first.
    shown(cx, window, "git-change-unstaged-web.txt").await;
    click(cx, window, "git-repository");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.within("popup-menu").click(0_usize, cx);
    })
    .expect("window");
    cx.run_until_parked();
    shown(cx, window, "git-no-changes").await;
    cx.wait_for(window, WAIT, |window, _| {
        window.try_find_by_label("api-main").is_some()
    })
    .await;
    assert!(!has(cx, window, "git-change-unstaged-web.txt"));
}

#[gpui_kit::test]
async fn a_repository_git_cannot_read_is_not_made_anew(cx: &mut TestAppContext) {
    let dir = changed_project();
    std::fs::remove_file(dir.path().join(".git/HEAD")).expect("remove");
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    shown(cx, window, "git-unread").await;
    let said = label(cx, window, "git-unread");
    assert!(said.starts_with("Git cannot read the repository"), "{said}");
    assert!(label(cx, window, "git-details").contains("not a git repository"));
    for id in ["git-init", "git-history", "git-changes"] {
        assert!(!has(cx, window, id), "{id}");
    }
}
