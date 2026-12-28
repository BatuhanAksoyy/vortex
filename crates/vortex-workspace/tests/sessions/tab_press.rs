//! A press on a session's tab goes to that session, whatever else changes in
//! the window as it does.

use gpui_kit::test::{ElementSnapshot, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Modifiers, MouseButton, TestAppContext, VisualTestContext,
    point, px,
};

use super::open;
use crate::common::{Stored, click, pick};

fn update<R>(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> R,
) -> R {
    let result = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            act(window, cx)
        })
        .expect("window");
    cx.run_until_parked();
    result
}

fn has(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    update(cx, window, |window, _| window.try_find(id).is_some())
}

/// Presses the name on the tab `at` from the left and lets go, each seen by a
/// frame of its own as a hand's are.
fn press_tab(cx: &mut TestAppContext, window: AnyWindowHandle, at: usize, button: MouseButton) {
    let name = update(cx, window, |window, _| {
        let tabs = window.find_all("chat-tab-title");
        let mut tabs: Vec<_> = tabs.iter().map(ElementSnapshot::bounds).collect();
        tabs.sort_by(|a, b| f32::from(a.origin.x).total_cmp(&f32::from(b.origin.x)));
        point(tabs[at].left() + px(60.), tabs[at].center().y)
    });
    let mut visual = VisualTestContext::from_window(window, cx);
    visual.simulate_mouse_move(name, None, Modifiers::default());
    visual.simulate_mouse_down(name, button, Modifiers::default());
    update(cx, window, |_, _| {});
    let mut visual = VisualTestContext::from_window(window, cx);
    visual.simulate_mouse_up(name, button, Modifiers::default());
    update(cx, window, |_, _| {});
}

/// A window whose first session waits for an answer, which tells it apart,
/// and whose second is a new one, shown.
fn two_sessions(cx: &mut TestAppContext) -> AnyWindowHandle {
    let window = open(cx, Stored::default());
    pick(cx, window, "s-new");
    click(cx, window, "chat-composer");
    update(cx, window, |window, cx| window.input("ask:first", cx));
    update(cx, window, |window, cx| window.press("enter", cx));
    click(cx, window, "chat-new-tab");
    assert!(!has(cx, window, "permission-prompt"), "the second is shown");
    window
}

#[gpui_kit::test]
fn a_press_goes_to_a_session_whose_browser_opens_or_closes(cx: &mut TestAppContext) {
    let window = two_sessions(cx);
    click(cx, window, "toggle-browser");
    update(cx, window, |window, cx| window.input("localhost:5173", cx));
    update(cx, window, |window, cx| window.press("enter", cx));
    assert!(has(cx, window, "browser"));
    for _ in 0..2 {
        press_tab(cx, window, 0, MouseButton::Left);
        assert!(has(cx, window, "permission-prompt"), "the first is shown");
        assert!(!has(cx, window, "browser"), "it has no page");
        press_tab(cx, window, 1, MouseButton::Left);
        assert!(!has(cx, window, "permission-prompt"), "the second is");
        assert!(has(cx, window, "browser"));
    }
    assert!(!has(cx, window, "conversations-overlay"), "nothing opened");
}

#[gpui_kit::test]
fn a_session_kept_open_after_all_does_not_take_the_place_of_the_one_shown(cx: &mut TestAppContext) {
    let window = two_sessions(cx);
    press_tab(cx, window, 0, MouseButton::Middle);
    assert!(has(cx, window, "ok"), "it is at work, so it asks");
    click(cx, window, "cancel");
    assert!(!has(cx, window, "permission-prompt"), "the second is shown");
    press_tab(cx, window, 0, MouseButton::Left);
    assert!(has(cx, window, "permission-prompt"), "one press goes there");
    assert!(!has(cx, window, "conversations-overlay"));
}
