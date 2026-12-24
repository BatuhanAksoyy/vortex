//! Files an agent writes while they are open, and files that are not UTF-8.

use std::time::Duration;

use gpui_kit::TestAppContext;
use gpui_kit::test::TestAppContextExt as _;

use super::super::project::*;
use super::{WAIT, open_readme};

#[gpui_kit::test]
async fn a_file_written_by_an_agent_keeps_the_cursor_and_undo(cx: &mut TestAppContext) {
    let dir = project();
    let file = dir.path().join("README.md");
    std::fs::write(&file, "one\ntwo\nthree\n").expect("write");
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    cx.executor().timer(Duration::from_millis(300)).await;
    cx.run_until_parked();
    click_label(cx, window, "Editor README.md");
    let end = if cfg!(target_os = "macos") {
        "cmd-down"
    } else {
        "ctrl-end"
    };
    press(cx, window, end);
    press(cx, window, "up");
    type_text(cx, window, "my ");
    press(cx, window, &primary("s"));
    let read = |file: &std::path::Path| std::fs::read_to_string(file).expect("read");
    let saved = file.clone();
    cx.wait_for(window, WAIT, move |_, _| {
        read(&saved) == "one\ntwo\nmy three\n"
    })
    .await;

    std::fs::write(&file, "zero\none\ntwo\nmy three\n").expect("write");
    cx.executor().timer(Duration::from_secs(3)).await;
    cx.run_until_parked();
    type_text(cx, window, "own ");
    press(cx, window, &primary("s"));
    let saved = file.clone();
    cx.wait_for(window, WAIT, move |_, _| {
        read(&saved) == "zero\none\ntwo\nmy own three\n"
    })
    .await;
}

#[gpui_kit::test]
fn a_file_that_is_not_utf8_is_shown_and_never_written(cx: &mut TestAppContext) {
    let dir = project();
    let file = dir.path().join("README.md");
    std::fs::write(&file, b"caf\xe9\n").expect("write");
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    assert!(has(cx, window, "editor-not-utf8"), "it says so");
    click_label(cx, window, "Editor README.md");
    type_text(cx, window, "x");
    press(cx, window, &primary("s"));
    assert_eq!(std::fs::read(&file).expect("read"), b"caf\xe9\n");
}

#[gpui_kit::test]
async fn a_deleted_file_says_so_and_is_not_brought_back_unasked(cx: &mut TestAppContext) {
    let dir = changed_project();
    let file = dir.path().join("README.md");
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    std::fs::remove_file(&file).expect("remove");
    click(cx, window, "files-refresh");
    shows(cx, window, "disk-restore").await;
    click_label(cx, window, "Editor README.md");
    type_text(cx, window, "mine ");
    press(cx, window, &primary("s"));
    shows(cx, window, "restore-file").await;
    click(cx, window, "cancel-save");
    assert!(!file.exists(), "not without a yes");
    press(cx, window, &primary("s"));
    shows(cx, window, "restore-file").await;
    click(cx, window, "restore-file");
    let saved = file.clone();
    cx.wait_for(window, WAIT, move |_, _| saved.exists()).await;
    assert!(!has(cx, window, "disk-restore"));
}

#[gpui_kit::test]
async fn a_file_git_calls_renamed_is_followed(cx: &mut TestAppContext) {
    let dir = changed_project();
    let root = vortex_sys::canonical(dir.path()).expect("canonical root");
    let (window, workspace) = open_workspace(cx, root.clone());
    let window = window.into();
    open_readme(cx, window);
    git(&root, &["checkout", "-q", "README.md"]);
    git(&root, &["mv", "README.md", "GUIDE.md"]);
    click(cx, window, "files-refresh");
    let to = root.join("GUIDE.md");
    cx.wait_for(window, WAIT, move |_, cx| {
        workspace.read(cx).active_file(cx).as_ref() == Some(&to)
    })
    .await;
}

#[gpui_kit::test]
async fn a_file_changed_while_it_is_edited_says_so(cx: &mut TestAppContext) {
    let dir = changed_project();
    let file = dir.path().join("README.md");
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    type_text(cx, window, "mine ");
    std::fs::write(&file, "# theirs\n").expect("write");
    click(cx, window, "files-refresh");
    shows(cx, window, "disk-compare").await;
    click(cx, window, "disk-compare");
    assert!(has(cx, window, "editor-changes"));
    click(cx, window, "disk-compare");
    // The agent does not see them yet, which the message box says.
    click(cx, window, "chat-composer");
    assert!(!has(cx, window, "chat-unsaved"));
    type_text(cx, window, "look at the README");
    assert!(has(cx, window, "chat-unsaved"));
}

async fn shows(cx: &mut TestAppContext, window: gpui_kit::AnyWindowHandle, id: &'static str) {
    use gpui_kit::test::TestWindowExt as _;
    cx.wait_for(window, WAIT, move |window, _| window.try_find(id).is_some())
        .await;
}
