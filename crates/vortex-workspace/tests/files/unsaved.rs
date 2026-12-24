//! What is written in the editor and not saved: closing the window asks
//! about it, and saving keeps what was written to the file meanwhile.

use std::{path::Path, time::Duration};

use gpui_kit::test::TestAppContextExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext};

use super::super::project::*;
use super::open_readme;

const START: &str = "one\ntwo\nthree\nfour\nfive\n";

/// `README.md` of the project at `root` in the editor, with `mine ` typed
/// before its first line.
async fn edited(cx: &mut TestAppContext, root: &Path) -> AnyWindowHandle {
    std::fs::write(root.join("README.md"), START).expect("write");
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    cx.executor().timer(Duration::from_millis(300)).await;
    cx.run_until_parked();
    click_label(cx, window, "Editor README.md");
    let top = if cfg!(target_os = "macos") {
        "cmd-up"
    } else {
        "ctrl-home"
    };
    press(cx, window, top);
    type_text(cx, window, "mine ");
    window
}

fn readme(root: &Path) -> String {
    std::fs::read_to_string(root.join("README.md")).expect("read")
}

fn close(cx: &mut TestAppContext, window: AnyWindowHandle) -> bool {
    let closed = gpui_kit::VisualTestContext::from_window(window, cx).simulate_close();
    cx.run_until_parked();
    closed
}

#[gpui_kit::test]
async fn closing_the_window_asks_about_unsaved_files(cx: &mut TestAppContext) {
    let dir = project();
    let window = edited(cx, dir.path()).await;
    assert!(!close(cx, window), "it asks");
    click(cx, window, "cancel-close");
    assert!(has(cx, window, "editor-pane"), "and stays");
    assert_eq!(readme(dir.path()), START);
    assert!(!close(cx, window));
    click(cx, window, "discard-changes");
    assert!(cx.update_window(window, |_, _, _| ()).is_err(), "closed");
    assert_eq!(readme(dir.path()), START, "without saving");
}

#[gpui_kit::test]
async fn unsaved_files_can_be_saved_on_the_way_out(cx: &mut TestAppContext) {
    let dir = project();
    let window = edited(cx, dir.path()).await;
    assert!(!close(cx, window));
    click(cx, window, "save-changes");
    for _ in 0..100 {
        if cx.update_window(window, |_, _, _| ()).is_err() {
            break;
        }
        cx.executor().timer(Duration::from_millis(20)).await;
    }
    assert!(cx.update_window(window, |_, _, _| ()).is_err(), "closed");
    assert_eq!(readme(dir.path()), format!("mine {START}"));
}

async fn closes(cx: &mut TestAppContext, window: AnyWindowHandle) {
    for _ in 0..100 {
        if cx.update_window(window, |_, _, _| ()).is_err() {
            return;
        }
        cx.executor().timer(Duration::from_millis(20)).await;
    }
    panic!("still open");
}

#[gpui_kit::test]
async fn enter_answers_with_the_button_the_keyboard_is_on(cx: &mut TestAppContext) {
    let dir = project();
    let window = edited(cx, dir.path()).await;
    assert!(!close(cx, window));
    press(cx, window, "shift-tab");
    press(cx, window, "enter");
    assert!(!has(cx, window, "save-changes"), "cancelled");
    assert_eq!(readme(dir.path()), START);
    assert!(!close(cx, window));
    press(cx, window, "enter");
    closes(cx, window).await;
    assert_eq!(readme(dir.path()), format!("mine {START}"));
}

#[gpui_kit::test]
async fn closing_goes_on_once_a_clash_is_settled(cx: &mut TestAppContext) {
    let dir = project();
    let window = edited(cx, dir.path()).await;
    let theirs = START.replace("one", "one, by an agent");
    std::fs::write(dir.path().join("README.md"), &theirs).expect("write");
    let clash = |cx: &mut TestAppContext| {
        assert!(!close(cx, window));
        click(cx, window, "save-changes");
    };
    let asked = |window: &mut gpui_kit::Window, _: &mut gpui_kit::App| {
        use gpui_kit::test::TestWindowExt as _;
        window.try_find("keep-mine").is_some()
    };
    clash(cx);
    cx.wait_for(window, Duration::from_secs(5), asked).await;
    press(cx, window, "enter");
    assert!(has(cx, window, "keep-mine"), "either loses something");
    click(cx, window, "cancel-save");
    assert!(has(cx, window, "editor-pane"), "so the window stays too");

    clash(cx);
    cx.wait_for(window, Duration::from_secs(5), asked).await;
    click(cx, window, "keep-mine");
    closes(cx, window).await;
    assert_eq!(readme(dir.path()), format!("mine {START}"));
}

#[gpui_kit::test]
async fn saving_keeps_what_an_agent_wrote_elsewhere_in_the_file(cx: &mut TestAppContext) {
    let dir = project();
    let window = edited(cx, dir.path()).await;
    let theirs = START.replace("five", "five, by an agent");
    std::fs::write(dir.path().join("README.md"), &theirs).expect("write");
    press(cx, window, &primary("s"));
    let (root, both) = (dir.path().to_path_buf(), format!("mine {theirs}"));
    cx.wait_for(window, Duration::from_secs(5), move |_, _| {
        readme(&root) == both
    })
    .await;
    assert!(close(cx, window), "nothing is left to save");
}

#[gpui_kit::test]
async fn a_line_both_changed_is_asked_about(cx: &mut TestAppContext) {
    let dir = project();
    let window = edited(cx, dir.path()).await;
    let theirs = START.replace("one", "one, by an agent");
    std::fs::write(dir.path().join("README.md"), &theirs).expect("write");
    press(cx, window, &primary("s"));
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        use gpui_kit::test::TestWindowExt as _;
        window.try_find("keep-mine").is_some()
    })
    .await;
    assert_eq!(readme(dir.path()), theirs, "nothing is written unasked");
    click(cx, window, "keep-mine");
    let root = dir.path().to_path_buf();
    cx.wait_for(window, Duration::from_secs(5), move |_, _| {
        readme(&root) == format!("mine {START}")
    })
    .await;
}
