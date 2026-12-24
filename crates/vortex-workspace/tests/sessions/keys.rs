//! Keys that are the chat's own while it has the keyboard.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};

use super::open;
use crate::common::{Stored, click};

#[gpui_kit::test]
fn the_start_key_goes_to_the_start_of_a_message_being_written(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    click(cx, window, "chat-composer");
    let typed = |cx: &mut TestAppContext, act: fn(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            act(window, cx);
        })
        .expect("window");
        cx.run_until_parked();
    };
    typed(cx, |window, cx| window.input("tests pass", cx));
    let start = if cfg!(target_os = "macos") {
        "cmd-up"
    } else {
        "ctrl-home"
    };
    cx.update_window(window, |_, window, cx| window.press(start, cx))
        .expect("window");
    typed(cx, |window, cx| window.press("pageup", cx));
    typed(cx, |window, cx| window.input("All ", cx));
    let command = if cfg!(target_os = "macos") {
        ["cmd-a", "cmd-c"]
    } else {
        ["ctrl-a", "ctrl-c"]
    };
    for key in command {
        cx.update_window(window, |_, window, cx| window.press(key, cx))
            .expect("window");
    }
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("All tests pass"));
}

#[gpui_kit::test]
fn a_new_session_has_a_key_of_its_own(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    let tabs = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find_all("chat-tab-title").len()
        })
        .expect("window")
    };
    assert_eq!(tabs(cx), 1);
    let new = if cfg!(target_os = "macos") {
        "cmd-n"
    } else {
        "ctrl-n"
    };
    cx.update_window(window, |_, window, cx| window.press(new, cx))
        .expect("window");
    cx.run_until_parked();
    assert_eq!(tabs(cx), 2);
}
