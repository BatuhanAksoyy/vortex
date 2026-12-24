//! Where a chat's commit goes: the card and the button say whether it is
//! pushed, and a push that fails is told.

use std::path::Path;

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{TestAppContext, component::WindowExt as _};

use super::{Chat, WAIT, WRITTEN, act, git, open, project, shown, turn};
use gpui_kit::test::TestAppContextExt as _;

/// A project that pushes each commit to a remote of its own, on `branch`.
fn pushing_project(branch: &str) -> (tempfile::TempDir, tempfile::TempDir) {
    let dir = project(r#"{"enabled": true, "trigger": "task_done"}"#);
    let root = dir.path();
    let settings = root.join(".vortex/settings.json");
    let text = std::fs::read_to_string(&settings).expect("read");
    std::fs::write(&settings, text.replace("never", "after_commit")).expect("write");
    git(root, &["commit", "-q", "-m", "Push", ".vortex"]);
    let remote = tempfile::tempdir().expect("tempdir");
    git(remote.path(), &["init", "-q", "--bare"]);
    let at = remote.path().to_string_lossy();
    git(root, &["remote", "add", "origin", &at]);
    if branch != "main" {
        git(root, &["switch", "-q", "-c", branch]);
    }
    (dir, remote)
}

async fn reviewed(cx: &mut TestAppContext, root: &Path) -> Chat {
    let chat = open(cx, root, WRITTEN);
    turn(cx, &chat, root).await;
    shown(cx, &chat, "commit-review").await;
    chat
}

fn says(cx: &mut TestAppContext, chat: &Chat, label: &'static str) -> bool {
    let mut found = false;
    act(cx, chat.window, |window, _| {
        found = window.try_find_by_label(label).is_some();
    });
    found
}

#[gpui_kit::test]
async fn the_card_says_that_it_pushes_and_does(cx: &mut TestAppContext) {
    let (dir, remote) = pushing_project("work");
    let chat = reviewed(cx, dir.path()).await;
    assert!(says(cx, &chat, "Commit 1 file to work and push?"));
    act(cx, chat.window, |window, cx| {
        window.click("commit-review-commit", cx);
    });
    let remote = remote.path().to_path_buf();
    cx.wait_for(chat.window, WAIT, move |_, _| {
        git(&remote, &["branch", "--list"]) == "work"
    })
    .await;
}

#[gpui_kit::test]
async fn the_card_says_that_a_protected_branch_stays(cx: &mut TestAppContext) {
    let (dir, _remote) = pushing_project("main");
    let chat = reviewed(cx, dir.path()).await;
    assert!(says(cx, &chat, "Commit 1 file to main?"));
    let mut stays = false;
    act(cx, chat.window, |window, _| {
        stays = window.try_find("commit-review-stays").is_some();
    });
    assert!(stays, "and why it is not pushed");
}

#[gpui_kit::test]
async fn the_button_says_what_it_does_with_the_git_page_never_opened(cx: &mut TestAppContext) {
    for (branch, label) in [("main", "Commit"), ("work", "Commit & push")] {
        let (dir, _remote) = pushing_project(branch);
        let chat = open(cx, dir.path(), "NOT_DONE");
        turn(cx, &chat, dir.path()).await;
        cx.wait_for(chat.window, WAIT, move |window, _| {
            window.find("chat-work-commit").label() == Some(label)
        })
        .await;
    }
}

#[gpui_kit::test]
async fn a_push_that_fails_after_the_commit_is_told(cx: &mut TestAppContext) {
    let (dir, remote) = pushing_project("work");
    let chat = reviewed(cx, dir.path()).await;
    drop(remote);
    act(cx, chat.window, |window, cx| {
        window.click("commit-review-commit", cx);
    });
    cx.wait_for(chat.window, WAIT, |window, cx| {
        !window.notifications(cx).is_empty()
    })
    .await;
}

#[gpui_kit::test]
async fn the_card_leaves_the_keyboard_to_a_message_being_written(cx: &mut TestAppContext) {
    let (dir, _remote) = pushing_project("work");
    let root = dir.path();
    let chat = open(cx, root, WRITTEN);
    act(cx, chat.window, |window, cx| {
        window.click("chat-composer", cx);
    });
    act(cx, chat.window, |window, cx| window.input("go", cx));
    act(cx, chat.window, |window, cx| window.press("enter", cx));
    act(cx, chat.window, |window, cx| window.input("and then", cx));
    std::fs::write(root.join("notes.txt"), "notes\n").expect("write");
    chat.end.send_blocking(()).expect("end the turn");
    shown(cx, &chat, "commit-review").await;
    act(cx, chat.window, |window, cx| window.input(" more", cx));
    let mut typed = String::new();
    act(cx, chat.window, |window, cx| {
        let input = window.focused_input(cx).expect("the composer");
        typed = input.value(cx).to_string();
    });
    assert_eq!(typed, "and then more");
}
