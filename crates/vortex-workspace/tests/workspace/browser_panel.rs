//! The browser's panel among several sessions, and in a window made
//! narrower.

use gpui_kit::{TestAppContext, VisualTestContext, px, size};

use super::super::project::*;
use super::{beside_chat::laid_out, bounds, says};

/// Types an address in the browser. No browser runs in tests, so the page
/// never loads, but the tab is no longer empty.
fn go_to(cx: &mut TestAppContext, window: gpui_kit::AnyWindowHandle, address: &str) {
    press(cx, window, &primary("a"));
    type_text(cx, window, address);
    press(cx, window, "enter");
}

#[gpui_kit::test]
fn a_page_stays_in_view_while_the_session_beside_it_has_none(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "toggle-browser");
    assert!(!has(cx, window, "browser-pin"), "there is one session");
    go_to(cx, window, "localhost:5173");
    click(cx, window, "chat-split-right");
    assert!(has(cx, window, "browser"), "the page is not taken away");
    assert_eq!(
        says(cx, window, "browser-session"),
        ["Session: New session"],
        "it says whose it is"
    );

    click(cx, window, "browser-own");
    assert!(!has(cx, window, "browser-session"));
    assert!(has(cx, window, "browser-notice"), "its own is empty");
}

#[gpui_kit::test]
fn a_pinned_browser_stays_for_every_session(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "toggle-browser");
    go_to(cx, window, "localhost:5173");
    click(cx, window, "chat-new-tab");
    assert!(
        !has(cx, window, "browser"),
        "the session of the page is out of sight"
    );
    press(cx, window, "ctrl-shift-tab");
    assert!(has(cx, window, "browser"));
    click(cx, window, "browser-pin");
    press(cx, window, "ctrl-tab");
    assert!(has(cx, window, "browser"), "pinned");
    assert!(has(cx, window, "browser-session"));
}

#[gpui_kit::test]
fn a_narrower_window_keeps_every_panel_inside(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "side_panel": "left", "browser": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-files");
    click_label(cx, window, "README.md");
    click(cx, window, "toggle-browser");
    for width in [1280., 1024., 940.] {
        let visual = VisualTestContext::from_window(window, cx);
        visual.simulate_resize(size(px(width), px(800.)));
        cx.run_until_parked();
        let [side, chat, browser] = bounds(cx, window, ["side-panel", "chat", "browser"]);
        assert!(side.right() <= chat.left() + px(1.), "{side:?} {chat:?}");
        assert!(
            chat.right() <= browser.left() + px(1.),
            "{chat:?} {browser:?}"
        );
        assert!(
            browser.right() <= px(width),
            "{browser:?} is within {width}"
        );
    }
}

#[gpui_kit::test]
fn every_tab_shows_however_many_sessions_there_are(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    for _ in 0..6 {
        click(cx, window, "chat-new-tab");
    }
    let [chat, last, _] = bounds(cx, window, ["chat", "chat-title", "activity-bar"]);
    assert!(last.right() <= chat.right(), "{last:?} in {chat:?}");
    assert!(last.size.width > px(40.), "{last:?} can be read");
}
