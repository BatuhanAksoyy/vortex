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

    cx.simulate_window_resize(window, size(px(600.), px(700.)));
    cx.run_until_parked();
    assert_eq!(count(cx, window, "chat-split-right"), 0);
    let (title, actions) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let title = window.find("chat-tab-title").bounds();
            (title, window.find("menu").bounds())
        })
        .expect("window");
    assert!(title.right() <= actions.left(), "{title:?} {actions:?}");

    click(cx, window, "menu");
    click_label(cx, window, "Split right");
    assert_eq!(count(cx, window, "chat"), 2, "the menu's item splits");
}

#[gpui_kit::test]
fn a_window_made_narrow_takes_from_the_panel_before_the_chat(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-files");
    cx.simulate_window_resize(window, size(px(640.), px(700.)));
    cx.run_until_parked();
    let (chat, send) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let chat = window.find("chat").bounds();
            (chat, window.find("chat-composer").bounds())
        })
        .expect("window");
    assert!(chat.size.width >= px(280.), "{chat:?}");
    assert!(send.right() <= px(640.), "{send:?}");
}

#[gpui_kit::test]
fn going_to_a_page_brings_a_hidden_panel_back(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    press(cx, window, &primary("b"));
    assert_eq!(count(cx, window, "side-panel"), 0, "hidden");
    press(cx, window, &primary("shift-e"));
    assert_eq!(count(cx, window, "side-panel"), 1);
}
