//! Closing a session whose turn still runs is asked first, however it is
//! closed; an idle one just closes.

use gpui_kit::test::{ClickOptions, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, MouseButton, TestAppContext};

use super::open;
use crate::common::{Stored, click};

const QUIT: &str = if cfg!(target_os = "macos") {
    "cmd-q"
} else {
    "ctrl-q"
};

/// A window with one session, its turn running.
fn working(cx: &mut TestAppContext) -> AnyWindowHandle {
    let window = open(cx, Stored::default());
    click(cx, window, "chat-composer");
    update(cx, window, |window, cx| window.input("work", cx));
    update(cx, window, |window, cx| window.press("enter", cx));
    window
}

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

/// Whether the user is asked before it closes.
fn asked(cx: &mut TestAppContext, window: AnyWindowHandle) -> bool {
    update(cx, window, |window, _| window.try_find("ok").is_some())
}

fn chats(cx: &mut TestAppContext, window: AnyWindowHandle) -> usize {
    update(cx, window, |window, _| window.find_all("chat").len())
}

#[gpui_kit::test]
fn the_process_of_a_closed_session_ends(cx: &mut TestAppContext) {
    let backend = Stored::default();
    let window = open(cx, backend.clone());
    click(cx, window, "chat-composer");
    update(cx, window, |window, cx| window.input("done", cx));
    update(cx, window, |window, cx| window.press("enter", cx));
    let ended = || backend.2.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(ended(), 0);
    click(cx, window, "chat-close");
    assert_eq!(chats(cx, window), 0);
    assert_eq!(ended(), 1);
}

#[gpui_kit::test]
fn a_session_at_work_closes_only_once_agreed_to(cx: &mut TestAppContext) {
    let window = working(cx);
    click(cx, window, "chat-close");
    assert_eq!(chats(cx, window), 1, "it asks");
    click(cx, window, "cancel");
    assert_eq!(chats(cx, window), 1, "it goes on");
    click(cx, window, "chat-close");
    click(cx, window, "ok");
    assert_eq!(chats(cx, window), 0);
}

#[gpui_kit::test]
fn a_middle_click_asks_too(cx: &mut TestAppContext) {
    let window = working(cx);
    update(cx, window, |window, cx| {
        let middle = ClickOptions::new().with_button(MouseButton::Middle);
        window.click_with_options("chat-tab-title", middle, cx);
    });
    assert_eq!(chats(cx, window), 1);
}

#[gpui_kit::test]
fn the_dock_leaves_closing_a_session_at_work_to_its_own_button(cx: &mut TestAppContext) {
    let window = working(cx);
    click(cx, window, "chat-new-tab");
    let dock_buttons = update(cx, window, |window, _| {
        (0..2_usize)
            .filter(|tab| {
                let bar = window.within("tab-bar");
                bar.try_find(("close-tab", *tab)).is_some()
            })
            .count()
    });
    assert_eq!(dock_buttons, 1, "on the idle one only");
    click(cx, window, "chat-close");
    assert!(asked(cx, window));
}

#[gpui_kit::test]
fn an_idle_session_closes_at_once(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    click(cx, window, "chat-close");
    assert_eq!(chats(cx, window), 0);
}

#[gpui_kit::test]
fn closing_the_window_and_quitting_ask_while_a_session_works(cx: &mut TestAppContext) {
    let window = working(cx);
    assert!(!gpui_kit::VisualTestContext::from_window(window, cx).simulate_close());
    cx.run_until_parked();
    assert_eq!(chats(cx, window), 1);
    click(cx, window, "cancel");
    update(cx, window, |window, cx| window.press(QUIT, cx));
    assert!(asked(cx, window));
    click(cx, window, "cancel");
    assert_eq!(chats(cx, window), 1);
}
