//! Terminals under split chats, and two shells side by side.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};

use super::super::project::*;
use super::{beside_chat::laid_out, bounds};

/// Each of `id`'s elements, left to right.
fn all_left_to_right(
    cx: &mut TestAppContext,
    window: gpui_kit::AnyWindowHandle,
    id: &'static str,
) -> Vec<gpui_kit::Bounds<gpui_kit::Pixels>> {
    let mut found = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let found = window.find_all(id);
            found
                .iter()
                .map(gpui_kit::test::ElementSnapshot::bounds)
                .collect::<Vec<_>>()
        })
        .expect("window");
    found.sort_by(|a, b| f32::from(a.left()).total_cmp(&f32::from(b.left())));
    found
}

#[gpui_kit::test]
fn split_chats_each_have_their_own_terminal_under_them(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "terminal": "bottom" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "chat-split-right");
    press(cx, window, "ctrl-`");
    let chats = all_left_to_right(cx, window, "chat");
    let terminals = all_left_to_right(cx, window, "terminal");
    assert_eq!(terminals.len(), 2, "one under each chat");
    for (chat, terminal) in chats.iter().zip(&terminals) {
        assert!(terminal.top() >= chat.bottom(), "{chat:?} {terminal:?}");
        assert!(
            terminal.left() >= chat.left() - gpui_kit::px(1.)
                && terminal.right() <= chat.right() + gpui_kit::px(1.),
            "{chat:?} {terminal:?}"
        );
    }

    // The right chat's close button takes only its terminal.
    let closes = all_left_to_right(cx, window, "terminal-close");
    let at = closes[1].center();
    cx.update_window(window, |_, window, cx| window.drag(at, at, cx))
        .expect("window");
    cx.run_until_parked();
    let terminals = all_left_to_right(cx, window, "terminal");
    assert_eq!(terminals.len(), 1, "the left one stays");
    assert!(terminals[0].left() < chats[1].left());

    // Toggled in the right chat, its terminal comes back.
    press(cx, window, "ctrl-`");
    assert_eq!(all_left_to_right(cx, window, "terminal").len(), 2);
}

#[gpui_kit::test]
fn a_terminal_placed_beside_the_chats_stays_one_for_the_active_chat(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "terminal": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "chat-split-right");
    press(cx, window, "ctrl-`");
    assert_eq!(all_left_to_right(cx, window, "terminal").len(), 1);
}

#[gpui_kit::test]
fn a_terminal_splits_to_show_two_shells_side_by_side(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "terminal": "bottom" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    press(cx, window, "ctrl-`");
    assert!(!has(cx, window, "terminal-beside"));
    click(cx, window, "terminal-split");
    assert!(
        has(cx, window, "terminal-beside"),
        "a second shell on the right"
    );
    let [terminal, beside, _] = bounds(cx, window, ["terminal", "terminal-beside", "activity-bar"]);
    assert!(
        beside.left() > terminal.left() + terminal.size.width / 4.,
        "{terminal:?} {beside:?}"
    );

    // Picking the right one's tab keeps both in view.
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal-tab-menu", 2_u32), cx);
    })
    .expect("window");
    cx.run_until_parked();
    assert!(has(cx, window, "terminal-beside"));

    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal-close-tab", 1_u32), cx);
    })
    .expect("window");
    cx.run_until_parked();
    assert!(has(cx, window, "terminal"), "one shell is left");
    assert!(!has(cx, window, "terminal-beside"), "and fills the panel");
}
