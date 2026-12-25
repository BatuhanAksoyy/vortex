//! What runs in a terminal: the keys it gets, what is found on its screen,
//! and that closing its session is asked first.

use std::time::Duration;

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, TestAppContext};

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

/// A workspace whose terminal has printed `made of parts` where nobody
/// typed it.
#[cfg(unix)]
async fn with_output(cx: &mut TestAppContext, dir: &std::path::Path) -> gpui_kit::AnyWindowHandle {
    let data = dir.join(".data");
    let (window, _) = open_workspace_keeping(cx, dir.to_path_buf(), Some(&data));
    let window = window.into();
    cx.executor().allow_parking();
    press(cx, window, "ctrl-`");
    cx.executor().timer(Duration::from_secs(1)).await;
    cx.run_until_parked();
    let ready = dir.join("ready");
    type_text(cx, window, "printf 'made of %s\\n' parts; touch ready");
    press(cx, window, "enter");
    cx.wait_for(window, Duration::from_secs(10), move |_, _| ready.exists())
        .await;
    cx.executor().timer(Duration::from_millis(300)).await;
    cx.run_until_parked();
    window
}

#[cfg(all(unix, not(target_os = "macos")))]
#[gpui_kit::test]
async fn a_shell_gets_the_keys_it_lives_by(cx: &mut TestAppContext) {
    let dir = project();
    let window = with_output(cx, dir.path()).await;
    let made = dir.path().join("made");
    // Ctrl+W takes the last word out, and closes no session or file.
    type_text(cx, window, "touch made wrong");
    press(cx, window, "ctrl-w");
    press(cx, window, "enter");
    cx.wait_for(window, Duration::from_secs(10), move |_, _| made.exists())
        .await;
    assert!(!dir.path().join("wrong").exists());
    assert!(has(cx, window, "chat"));
}

#[cfg(unix)]
#[gpui_kit::test]
async fn words_on_the_screen_are_found(cx: &mut TestAppContext) {
    let dir = project();
    let window = with_output(cx, dir.path()).await;
    press(
        cx,
        window,
        if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-shift-f"
        },
    );
    assert!(has(cx, window, "terminal-find"));
    type_text(cx, window, "made of parts");
    cx.executor().timer(Duration::from_millis(300)).await;
    assert_eq!(super::says(cx, window, "terminal-found"), ["1 of 1"]);
    press(cx, window, "escape");
    assert!(!has(cx, window, "terminal-find"));
}

#[cfg(unix)]
#[gpui_kit::test]
async fn what_is_selected_on_the_screen_goes_to_the_agent(cx: &mut TestAppContext) {
    let dir = project();
    let window = with_output(cx, dir.path()).await;
    let bounds = super::bounds(cx, window, ["terminal", "terminal-new", "activity-bar"])[0];
    let from = gpui_kit::point(
        bounds.left() + gpui_kit::px(12.),
        bounds.top() + gpui_kit::px(50.),
    );
    let to = gpui_kit::point(
        bounds.right() - gpui_kit::px(40.),
        from.y + gpui_kit::px(60.),
    );
    cx.update_window(window, |_, window, cx| window.drag(from, to, cx))
        .expect("window");
    cx.run_until_parked();
    press(cx, window, &primary("shift-l"));
    let attached = super::says(cx, window, "chat-attachment-0");
    assert!(
        attached.iter().any(|title| title.starts_with("Terminal, ")),
        "{attached:?}"
    );
}

#[cfg(unix)]
#[gpui_kit::test]
async fn another_session_starts_its_shell_once_typed_to(cx: &mut TestAppContext) {
    let dir = project();
    let window = with_output(cx, dir.path()).await;
    // In the terminal the keys for a new session are the shell's.
    click(cx, window, "chat");
    press(cx, window, &primary("n"));
    assert!(
        has(cx, window, "terminal-asleep"),
        "no shell nobody asked for"
    );
    click(cx, window, "terminal-asleep");
    press(cx, window, "a");
    assert!(!has(cx, window, "terminal-asleep"));
}
