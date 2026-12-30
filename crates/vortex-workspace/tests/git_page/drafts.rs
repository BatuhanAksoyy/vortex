//! The message box: what is written in it is for one repository and one
//! commit.

use std::{path::Path, time::Duration};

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
    shown(cx, window, "git-commit-box").await;
    window
}

/// A repository in `root` with `name.txt` committed.
fn repository(root: &Path, name: &str) {
    std::fs::create_dir_all(root).expect("mkdir");
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "Vortex"]);
    git(root, &["config", "user.email", "vortex@example.com"]);
    std::fs::write(root.join(format!("{name}.txt")), "a\n").expect("write");
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "start"]);
}

/// The text in the message box.
fn message(cx: &mut TestAppContext, window: AnyWindowHandle) -> String {
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
    click_label(cx, window, "Commit message");
    press(cx, window, &primary("a"));
    press(cx, window, &primary("c"));
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    copied.unwrap_or_default()
}

fn write(cx: &mut TestAppContext, window: AnyWindowHandle, text: &str) {
    click_label(cx, window, "Commit message");
    press(cx, window, &primary("a"));
    type_text(cx, window, text);
}

#[gpui_kit::test]
async fn the_repository_shown_stays_and_has_its_own_message(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in ["api", "web"] {
        repository(&dir.path().join(name), name);
    }
    std::fs::write(dir.path().join("web/web.txt"), "b\n").expect("write");
    let window = git_page(cx, dir.path()).await;
    shown(cx, window, "git-change-unstaged-web.txt").await;
    write(cx, window, "For the web");

    std::fs::write(dir.path().join("api/api.txt"), "b\n").expect("write");
    std::fs::write(dir.path().join("web/new.txt"), "b\n").expect("write");
    click(cx, window, "git-refresh");
    shown(cx, window, "git-change-untracked-new.txt").await;
    assert!(!has(cx, window, "git-change-unstaged-api.txt"));

    click(cx, window, "git-repository");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.within("popup-menu").click(0_usize, cx);
    })
    .expect("window");
    cx.run_until_parked();
    shown(cx, window, "git-change-unstaged-api.txt").await;
    assert_eq!(message(cx, window), "");
    click(cx, window, "git-repository");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.within("popup-menu").click(1_usize, cx);
    })
    .expect("window");
    cx.run_until_parked();
    shown(cx, window, "git-change-unstaged-web.txt").await;
    assert_eq!(message(cx, window), "For the web");
}

#[gpui_kit::test]
async fn what_is_written_during_a_commit_is_for_the_next(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    repository(root, "a");
    std::fs::write(root.join("a.txt"), "b\n").expect("write");
    git(root, &["add", "."]);
    let window = git_page(cx, root).await;
    shown(cx, window, "git-change-staged-a.txt").await;
    write(cx, window, "First");
    // All before the commit gets to run.
    for typed in [&*primary("enter"), &primary("a"), "S", "e", "c"] {
        cx.update_window(window, |_, window, cx| match typed.len() {
            1 => window.input(typed, cx),
            _ => window.press(typed, cx),
        })
        .expect("window");
    }
    shown(cx, window, "git-no-changes").await;
    assert_eq!(message(cx, window), "Sec");
}

#[gpui_kit::test]
async fn an_aborted_merge_takes_its_message_along(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    repository(root, "a");
    git(root, &["checkout", "-q", "-b", "side"]);
    std::fs::write(root.join("a.txt"), "side\n").expect("write");
    git(root, &["commit", "-q", "-am", "side"]);
    git(root, &["checkout", "-q", "main"]);
    std::fs::write(root.join("a.txt"), "main\n").expect("write");
    git(root, &["commit", "-q", "-am", "main"]);
    let merged = std::process::Command::new("git")
        .args(["merge", "-q", "side"])
        .current_dir(root)
        .output()
        .expect("git merge");
    assert!(!merged.status.success(), "it clashes");
    let window = git_page(cx, root).await;
    shown(cx, window, "git-ongoing").await;
    assert_eq!(message(cx, window), "Merge branch 'side'");
    click(cx, window, "git-abort");
    click(cx, window, "ok");
    shown(cx, window, "git-no-changes").await;
    assert_eq!(message(cx, window), "");
}
