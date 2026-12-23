//! A right click on an open file's tab, anywhere on it, opens its menu.

use std::time::Duration;

use gpui_kit::test::{TestAppContextExt as _, TestEventExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, MouseButton, TestAppContext, point, px};

use super::super::project::*;

/// The menu's items by their place, separators counted.
const CLOSE: usize = 0;
const CLOSE_OTHERS: usize = 1;
const CLOSE_ALL: usize = 2;
const COPY_PATH: usize = 5;
const COPY_RELATIVE_PATH: usize = 6;

fn open(cx: &mut TestAppContext, window: AnyWindowHandle, name: &str) {
    press(cx, window, &primary("p"));
    type_text(cx, window, name);
    press(cx, window, "enter");
}

/// Opens `README.md`, then `main.rs`, which is shown.
fn open_two(cx: &mut TestAppContext, window: AnyWindowHandle) {
    open(cx, window, "README");
    open(cx, window, "main");
    // The panel is as wide as one tab at first; both are to be in view.
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let edge = window.find("editor-pane").bounds();
        let from = point(edge.right(), edge.center().y);
        window.drag(from, point(from.x + px(250.), from.y), cx);
    })
    .expect("window");
    cx.run_until_parked();
    assert_eq!(open_tabs(cx, window), [true, true]);
}

/// Which of the first two files opened still have their tab.
fn open_tabs(cx: &mut TestAppContext, window: AnyWindowHandle) -> [bool; 2] {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        [0_u64, 1].map(|id| window.try_find(("close-editor-tab", id)).is_some())
    })
    .expect("window")
}

/// Right-clicks the tab of the file opened as `id`, `left` of its close
/// button's centre.
fn right_click_tab(cx: &mut TestAppContext, window: AnyWindowHandle, id: u64, left: f32) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let mut at = window.find(("close-editor-tab", id)).bounds().center();
        at.x -= px(left);
        window.pointer_down(at, MouseButton::Right, cx);
        window.pointer_up(at, MouseButton::Right, cx);
    })
    .expect("window");
    cx.run_until_parked();
}

fn choose(cx: &mut TestAppContext, window: AnyWindowHandle, item: usize) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.within("popup-menu").click(item, cx);
    })
    .expect("window");
    cx.run_until_parked();
}

fn copied(cx: &TestAppContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

#[gpui_kit::test]
fn the_menu_opens_from_all_of_the_tab_and_closes_that_file(cx: &mut TestAppContext) {
    let dir = project();
    let (window, workspace) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_two(cx, window);
    let left_edge = cx
        .update_window(window, |_, window, _| {
            let bar = window.find("editor-pane").bounds();
            let close = window.find(("close-editor-tab", 0_u64)).bounds();
            f32::from(close.center().x - bar.left())
        })
        .expect("window");
    // On the close button, on the name, and on the icon at the tab's start.
    for left in [0., 40., left_edge - 12.] {
        right_click_tab(cx, window, 0, left);
        assert!(has(cx, window, "popup-menu"), "{left} left of the button");
        press(cx, window, "escape");
        assert!(!has(cx, window, "popup-menu"));
    }
    right_click_tab(cx, window, 0, 40.);
    choose(cx, window, CLOSE);
    assert_eq!(open_tabs(cx, window), [false, true]);
    let shown = cx.update(|cx| workspace.read(cx).active_file(cx));
    assert!(shown.is_some_and(|path| path.ends_with("src/main.rs")));
}

#[gpui_kit::test]
fn beside_the_tabs_no_menu_opens(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open(cx, window, "main");
    right_click_tab(cx, window, 0, -40.);
    assert!(!has(cx, window, "popup-menu"));
    type_text(cx, window, "typed");
    press(cx, window, &primary("w"));
    assert!(has(cx, window, "cancel-close"), "the file kept the focus");
}

#[gpui_kit::test]
fn the_others_close_and_the_paths_are_copied(cx: &mut TestAppContext) {
    let dir = project();
    let root = vortex_sys::canonical(dir.path()).expect("canonical root");
    let (window, _) = open_workspace(cx, root.clone());
    let window = window.into();
    open_two(cx, window);

    right_click_tab(cx, window, 1, 40.);
    choose(cx, window, COPY_RELATIVE_PATH);
    assert_eq!(copied(cx).as_deref(), Some("src/main.rs"));
    right_click_tab(cx, window, 1, 40.);
    choose(cx, window, COPY_PATH);
    let path = root.join("src/main.rs").display().to_string();
    assert_eq!(copied(cx), Some(path));

    right_click_tab(cx, window, 0, 40.);
    choose(cx, window, CLOSE_OTHERS);
    assert_eq!(open_tabs(cx, window), [true, false]);
}

#[gpui_kit::test]
async fn closing_all_asks_once_and_saves_what_was_typed(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_two(cx, window);
    type_text(cx, window, "one");
    open(cx, window, "README");
    type_text(cx, window, "two");

    right_click_tab(cx, window, 1, 40.);
    choose(cx, window, CLOSE_ALL);
    assert!(has(cx, window, "cancel-close"), "it asks first");
    press(cx, window, "escape");
    assert!(!has(cx, window, "cancel-close"), "it asked once");
    assert!(has(cx, window, "editor-pane"), "all kept");

    right_click_tab(cx, window, 1, 40.);
    choose(cx, window, CLOSE_ALL);
    click(cx, window, "save-changes");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find("editor-pane").is_none()
    })
    .await;
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name));
    assert!(read("src/main.rs").expect("read").contains("one"));
    assert!(read("README.md").expect("read").contains("two"));
}
