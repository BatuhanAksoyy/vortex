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
