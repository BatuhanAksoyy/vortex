//! Closing a session whose terminal runs a program is asked first.

use std::time::Duration;

use gpui_kit::TestAppContext;
use gpui_kit::test::TestAppContextExt as _;

use super::super::project::*;

#[cfg(unix)]
#[gpui_kit::test]
async fn a_program_in_a_terminal_ends_only_once_agreed_to(cx: &mut TestAppContext) {
    let dir = project();
    let data = tempfile::tempdir().expect("data");
    let started = dir.path().join("started");
    let (window, _) = open_workspace_keeping(cx, dir.path().to_path_buf(), Some(data.path()));
    let window = window.into();
    // The shell's output wakes the test from its own thread.
    cx.executor().allow_parking();
    press(cx, window, "ctrl-`");
    cx.executor().timer(Duration::from_secs(1)).await;
    cx.run_until_parked();
    type_text(cx, window, "touch started; sleep 60");
    press(cx, window, "enter");
    cx.wait_for(window, Duration::from_secs(10), move |_, _| {
        started.exists()
    })
    .await;

    click(cx, window, "chat-close");
    assert!(has(cx, window, "chat"), "it asks");
    click(cx, window, "cancel");
    assert!(has(cx, window, "chat"));
    let closed = gpui_kit::VisualTestContext::from_window(window, cx).simulate_close();
    cx.run_until_parked();
    assert!(!closed, "and so does the window");
    click(cx, window, "cancel");
    click(cx, window, "chat-close");
    click(cx, window, "ok");
    assert!(!has(cx, window, "chat"));
}
