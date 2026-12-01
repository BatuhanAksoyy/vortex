//! A middle click closes the tab under it, in each strip that has tabs to close.

use gpui_kit::test::{ClickOptions, TestWindowExt as _};
use gpui_kit::{AppContext as _, MouseButton, TestAppContext};

use super::super::project::*;

fn middle_click(
    cx: &mut TestAppContext,
    window: gpui_kit::AnyWindowHandle,
    id: impl Into<gpui_kit::ElementId>,
) {
    let id = id.into();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let middle = ClickOptions::new().with_button(MouseButton::Middle);
        window.click_with_options(id, middle, cx);
    })
    .expect("window");
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_middle_click_closes_the_terminal_tab_under_it(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    press(cx, window, "ctrl-`");
    click(cx, window, "terminal-new");
    middle_click(cx, window, ("terminal-tab-menu", 1_u32));
    assert!(
        !has_numbered(cx, window, "terminal-close-tab", 1),
        "that tab is closed"
    );
    assert!(
        has_numbered(cx, window, "terminal-close-tab", 2),
        "the other stays"
    );
    assert!(has(cx, window, "terminal"));
}

#[gpui_kit::test]
fn a_middle_click_closes_the_chat_tab_under_it(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    assert!(has(cx, window, "chat-tab-title"));
    middle_click(cx, window, "chat-tab-title");
    assert!(
        !has(cx, window, "chat-tab-title"),
        "closed, as with its button"
    );
}

#[gpui_kit::test]
fn a_middle_click_closes_the_editor_tab_under_it(cx: &mut TestAppContext) {
    let dir = project();
    let (window, workspace) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    press(cx, window, &primary("p"));
    type_text(cx, window, "README");
    press(cx, window, "enter");
    assert!(cx.update(|cx| workspace.read(cx).active_file(cx)).is_some());
    middle_click(cx, window, ("close-editor-tab", 0_u64));
    assert_eq!(cx.update(|cx| workspace.read(cx).active_file(cx)), None);
}

fn has_numbered(
    cx: &mut TestAppContext,
    window: gpui_kit::AnyWindowHandle,
    name: &'static str,
    number: u32,
) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find((name, number)).is_some()
    })
    .expect("window")
}
