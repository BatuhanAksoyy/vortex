//! Turning from one arrangement of the panels to another by name.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext};

use super::super::project::*;

fn side_width(cx: &mut TestAppContext, window: AnyWindowHandle) -> f32 {
    let width = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find("side-panel").bounds().size.width
    });
    f32::from(width.expect("window"))
}

#[gpui_kit::test]
fn a_layout_turns_the_panels_and_goes_back(cx: &mut TestAppContext) {
    let (dir, data) = (changed_project(), tempfile::tempdir().expect("temp dir"));
    let root = dir.path().to_path_buf();
    let (window, _) = open_workspace_keeping(cx, root, Some(data.path()));
    let window = window.into();
    click(cx, window, "activity-files");
    let by_hand = side_width(cx, window);

    for key in [primary("k"), "2".to_owned()] {
        press(cx, window, &key);
    }
    assert!(has(cx, window, "git-page"));
    let reviewing = side_width(cx, window);
    assert!(reviewing > by_hand * 1.2, "{by_hand:?} {reviewing:?}");

    for key in [primary("k"), "1".to_owned()] {
        press(cx, window, &key);
    }
    assert!(!has(cx, window, "side-panel"), "only the chat");
    assert!(has(cx, window, "chat"));
    for key in [primary("k"), "1".to_owned()] {
        press(cx, window, &key);
    }
    assert!(has(cx, window, "files-tree"), "as it was by hand");
    assert!((side_width(cx, window) - by_hand).abs() < 1.);
}

#[gpui_kit::test]
fn the_users_own_layout_is_kept_and_deleted(cx: &mut TestAppContext) {
    let (dir, data) = (project(), tempfile::tempdir().expect("temp dir"));
    let root = dir.path().to_path_buf();
    let (window, _) = open_workspace_keeping(cx, root, Some(data.path()));
    let window = window.into();
    let run = |cx: &mut TestAppContext, command: &str| {
        press(cx, window, "f1");
        type_text(cx, window, command);
        press(cx, window, "enter");
    };
    click(cx, window, "activity-search");
    run(cx, "Save layout as");
    type_text(cx, window, "Looking");
    press(cx, window, "enter");
    run(cx, "Layout: Sessions");
    assert!(!has(cx, window, "side-panel"));
    run(cx, "Layout: Looking");
    assert!(has(cx, window, "search-side"));
    let kept = data.path().join("panel-layouts.json");
    let names = || std::fs::read_to_string(&kept).expect("kept");
    assert!(names().contains("Looking"));
    run(cx, "Delete layout: Looking");
    assert!(!names().contains("Looking"));
}
