//! A narrow chat's tab bar: its actions share one menu, so the tab keeps
//! room for its name.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext, px, size};

use super::super::project::*;

fn count(cx: &mut TestAppContext, window: gpui_kit::AnyWindowHandle, id: &'static str) -> usize {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all(id).len()
    })
    .expect("window")
}

#[gpui_kit::test]
fn a_narrow_chat_gathers_its_tab_actions_in_a_menu(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    assert_eq!(
        count(cx, window, "chat-split-right"),
        1,
        "a wide chat shows them"
    );
    assert_eq!(count(cx, window, "chat-tab-actions"), 0);

    cx.simulate_window_resize(window, size(px(600.), px(700.)));
    cx.run_until_parked();
    assert_eq!(count(cx, window, "chat-split-right"), 0);
    assert_eq!(count(cx, window, "chat-tab-actions"), 1);
    let (title, actions) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let title = window.find("chat-tab-title").bounds();
            (title, window.find("chat-tab-actions").bounds())
        })
        .expect("window");
    assert!(title.right() <= actions.left(), "{title:?} {actions:?}");

    click(cx, window, "chat-tab-actions");
    click_label(cx, window, "Split right");
    assert_eq!(count(cx, window, "chat"), 2, "the menu's item splits");
}
