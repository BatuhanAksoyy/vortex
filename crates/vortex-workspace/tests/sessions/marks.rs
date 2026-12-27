//! What a tab says of its session, and going through the sessions from the
//! command palette.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext};

use super::open;
use crate::common::{Stored, click};

pub(super) fn update(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App),
) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        act(window, cx);
    })
    .expect("window");
    cx.run_until_parked();
}

pub(super) fn send(cx: &mut TestAppContext, window: AnyWindowHandle, message: &str) {
    click(cx, window, "chat-composer");
    update(cx, window, |window, cx| window.input(message, cx));
    update(cx, window, |window, cx| window.press("enter", cx));
}

/// Runs the command named `label` from the palette.
pub(super) fn run(cx: &mut TestAppContext, window: AnyWindowHandle, label: &str) {
    update(cx, window, |window, cx| window.press("f1", cx));
    update(cx, window, |window, cx| window.input(label, cx));
    update(cx, window, |window, cx| window.press("enter", cx));
}

fn marks(cx: &mut TestAppContext, window: AnyWindowHandle) -> Vec<String> {
    let mut marks = Vec::new();
    update(cx, window, |window, _| {
        marks = window
            .find_all("chat-mark")
            .iter()
            .filter_map(|mark| mark.label().map(ToString::to_string))
            .collect();
    });
    marks
}

pub(super) fn asked(cx: &mut TestAppContext, window: AnyWindowHandle) -> bool {
    let mut asked = false;
    update(cx, window, |window, _| {
        asked = window.try_find("permission-prompt").is_some();
    });
    asked
}

#[gpui_kit::test]
fn a_tab_tells_a_session_that_waits_from_one_at_work(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    assert!(marks(cx, window).is_empty(), "an idle session");
    send(cx, window, "ask:first");
    run(cx, window, "New Session");
    send(cx, window, "work");
    assert_eq!(marks(cx, window), ["Waiting for you", "Working"]);
}

#[gpui_kit::test]
fn the_palette_goes_to_the_session_that_waits(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    send(cx, window, "ask:first");
    run(cx, window, "New Session");
    run(cx, window, "New Session");
    assert!(!asked(cx, window), "another session is shown");
    run(cx, window, "Next Session Waiting");
    assert!(asked(cx, window));
    run(cx, window, "Previous Session");
    assert!(!asked(cx, window));
    run(cx, window, "Next Session");
    assert!(asked(cx, window), "round to the first again");
}
