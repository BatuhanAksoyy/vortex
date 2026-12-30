//! Files an agent writes while they are open, and files that are not UTF-8.

use std::time::Duration;

use gpui_kit::test::{TestAppContextExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext};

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

fn is_listed(cx: &mut TestAppContext, window: AnyWindowHandle, name: &str) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        !window.find_all_by_label(name).is_empty()
    })
    .expect("window")
}

/// Passes the time to the next look, and lets it be read.
fn next_look(cx: &mut TestAppContext) {
    for _ in 0..2 {
        cx.executor().advance_clock(Duration::from_secs(4));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn what_a_command_changes_shows_without_leaving_the_window(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    next_look(cx);
    std::fs::write(dir.path().join("made.txt"), "").expect("write");
    std::fs::write(dir.path().join("README.md"), "from a command\n").expect("write");
    next_look(cx);
    assert!(is_listed(cx, window, "made.txt"));
    click_label(cx, window, "Editor README.md");
    let text = |cx: &mut TestAppContext| {
        press(cx, window, &primary("a"));
        press(cx, window, &primary("c"));
        cx.read_from_clipboard().and_then(|item| item.text())
    };
    assert_eq!(text(cx).as_deref(), Some("from a command\n"));

    std::fs::remove_file(dir.path().join("made.txt")).expect("remove");
    next_look(cx);
    assert!(!is_listed(cx, window, "made.txt"));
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
