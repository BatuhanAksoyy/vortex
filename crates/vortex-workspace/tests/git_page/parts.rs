//! Throwing changes away and taking them apart, what is not saved yet, and
//! files that hold secrets.

use std::{path::Path, process::Command, time::Duration};

use gpui_kit::test::{TestAppContextExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext};

use super::super::project::*;

const WAIT: Duration = Duration::from_secs(5);

async fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.wait_for(window, WAIT, move |window, _| window.try_find(id).is_some())
        .await;
}

fn answer(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(root).output();
    String::from_utf8_lossy(&output.expect("git").stdout).into_owned()
}

/// A repository whose `letters.txt` changed at both ends.
fn two_hunks() -> tempfile::TempDir {
    let dir = project();
    let root = dir.path();
    let letters: Vec<String> = ('a'..='p').map(|letter| format!("{letter}\n")).collect();
    std::fs::write(root.join("letters.txt"), letters.concat()).expect("write");
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "Vortex"]);
    git(root, &["config", "user.email", "vortex@example.com"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "start"]);
    let changed = letters.concat().replace("a\n", "A\n").replace("p\n", "P\n");
    std::fs::write(root.join("letters.txt"), changed).expect("write");
    dir
}

async fn git_page(cx: &mut TestAppContext, root: &Path) -> AnyWindowHandle {
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    shown(cx, window, "git-branch").await;
    window
}

fn pick(cx: &mut TestAppContext, window: AnyWindowHandle, item: usize) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.within("popup-menu").click(item, cx);
    })
    .expect("window");
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn a_hunk_is_staged_from_its_diff(cx: &mut TestAppContext) {
    let dir = two_hunks();
    let root = dir.path();
    let window = git_page(cx, root).await;
    shown(cx, window, "git-diff").await;
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(("git-hunk", 0_usize), cx);
    })
    .expect("window");
    cx.run_until_parked();
    pick(cx, window, 0);
    shown(cx, window, "git-change-staged-letters.txt").await;
    let staged = answer(root, &["diff", "--cached", "--no-color"]);
    assert!(staged.contains("+A") && !staged.contains("+P"), "{staged}");
    let left = answer(root, &["diff", "--no-color"]);
    assert!(left.contains("+P") && !left.contains("+A"), "{left}");
}

#[gpui_kit::test]
async fn a_file_is_discarded_once_the_user_says_so(cx: &mut TestAppContext) {
    let dir = two_hunks();
    let root = dir.path();
    let window = git_page(cx, root).await;
    shown(cx, window, "git-change-unstaged-letters.txt").await;
    click(cx, window, "git-discard-unstaged-letters.txt");
    assert!(answer(root, &["diff"]).contains("+A"), "not before");
    click(cx, window, "ok");
    let folder = root.to_path_buf();
    cx.wait_for(window, WAIT, move |_, _| {
        answer(&folder, &["status", "--porcelain"]).is_empty()
    })
    .await;
    shown(cx, window, "git-no-changes").await;
}

#[gpui_kit::test]
async fn a_file_of_secrets_is_asked_about(cx: &mut TestAppContext) {
    let dir = two_hunks();
    let root = dir.path();
    std::fs::write(root.join(".env"), "KEY=1\n").expect("write");
    let window = git_page(cx, root).await;
    shown(cx, window, "git-change-untracked-.env").await;
    click(cx, window, "git-stage-all-untracked");
    assert!(has(cx, window, "ignore"), "it asks");
    click(cx, window, "ignore");
    shown(cx, window, "git-change-untracked-.gitignore").await;
    let ignored = std::fs::read_to_string(root.join(".gitignore")).expect("read");
    assert_eq!(ignored, "/.env\n");
    assert!(!has(cx, window, "git-change-untracked-.env"));
}

#[gpui_kit::test]
async fn what_is_not_saved_is_said_before_a_commit(cx: &mut TestAppContext) {
    let dir = two_hunks();
    let root = dir.path();
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-files");
    click_label(cx, window, "README.md");
    press(cx, window, "enter");
    type_text(cx, window, "typed ");
    click(cx, window, "activity-git");
    shown(cx, window, "git-unsaved").await;
    click(cx, window, "git-save-and-stage");
    shown(cx, window, "git-change-staged-README.md").await;
    assert!(!has(cx, window, "git-unsaved"));
    let staged = answer(root, &["show", ":README.md"]);
    assert!(staged.contains("typed "), "{staged}");
}

#[gpui_kit::test]
async fn a_changed_picture_is_shown_as_it_was_and_is(cx: &mut TestAppContext) {
    // One red pixel.
    const PIXEL: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let dir = two_hunks();
    let root = dir.path();
    git(root, &["checkout", "-q", "letters.txt"]);
    std::fs::write(root.join("dot.png"), PIXEL).expect("write");
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "Add a dot"]);
    let longer = [PIXEL, b"\0more"].concat();
    std::fs::write(root.join("dot.png"), &longer).expect("write");
    let window = git_page(cx, root).await;
    shown(cx, window, "git-picture-Before").await;
    assert!(has(cx, window, "git-picture-After"));
    // Beside other files too, each under its own name.
    std::fs::write(root.join("README.md"), "# new\n").expect("write");
    git(root, &["commit", "-qam", "Both"]);
    click(cx, window, "git-refresh");
    cx.wait_for(window, WAIT, |window, _| {
        window.try_find_by_label("Both").is_some()
    })
    .await;
    click_label(cx, window, "Both");
    shown(cx, window, "git-picture-Before").await;
    assert!(has(cx, window, "git-diff"), "with the lines of the other");
}
