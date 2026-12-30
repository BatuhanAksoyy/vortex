//! A window too narrow for all of a page: the page shows one of its sides at
//! a time, and what opens and closes things stays in reach.

use std::time::Duration;

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext, px, size};

use super::super::project::*;

const HIT: (&str, usize) = ("search-hit", 0);

fn resize(cx: &mut TestAppContext, window: AnyWindowHandle, width: f32) {
    cx.simulate_window_resize(window, size(px(width), px(700.)));
    cx.run_until_parked();
    // What the first frame measures, the next one goes by.
    for _ in 0..2 {
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .expect("window");
        cx.run_until_parked();
    }
}

fn open_readme(cx: &mut TestAppContext, window: AnyWindowHandle) {
    press(cx, window, &primary("p"));
    type_text(cx, window, "README");
    press(cx, window, "enter");
}

#[gpui_kit::test]
fn a_narrow_files_page_goes_between_the_tree_and_the_file(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    assert!(has(cx, window, "files-tree"), "both, while there is room");

    resize(cx, window, 640.);
    assert!(has(cx, window, "editor-pane"), "the open file has the page");
    assert!(!has(cx, window, "files-tree"));
    click(cx, window, "side-toggle-list");
    assert!(has(cx, window, "files-tree"));
    assert!(!has(cx, window, "editor-pane"));

    open_readme(cx, window);
    assert!(has(cx, window, "editor-pane"), "opening one goes to it");
    resize(cx, window, 1280.);
    assert!(has(cx, window, "files-tree"), "both again");
    assert!(has(cx, window, "editor-pane"));
}

#[gpui_kit::test]
async fn the_results_are_put_away_and_a_search_brings_them_back(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    press(cx, window, &primary("shift-f"));
    type_text(cx, window, "demo");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find(HIT).is_some()
    })
    .await;
    assert!(has(cx, window, "editor-pane"));

    click(cx, window, "side-toggle-list");
    assert!(!has(cx, window, HIT), "put away");
    assert!(has(cx, window, "editor-pane"), "the file has the room");
    press(cx, window, &primary("shift-f"));
    assert!(has(cx, window, HIT), "searching needs them");

    resize(cx, window, 640.);
    assert!(has(cx, window, HIT));
    assert!(!has(cx, window, "editor-pane"), "one of the two");
    click(cx, window, "side-toggle-list");
    assert!(has(cx, window, "editor-pane"));
    assert!(!has(cx, window, HIT));
}

#[gpui_kit::test]
fn the_status_bar_keeps_the_terminal_in_reach(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    for width in [1280., 800., 640.] {
        resize(cx, window, width);
        let toggle = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.find("terminal-toggle").bounds()
            })
            .expect("window");
        assert!(toggle.right() <= px(width), "{toggle:?} in {width}");
        assert!(toggle.size.width >= px(14.), "{toggle:?} in {width}");
    }
}

#[gpui_kit::test]
fn an_edited_tab_says_so_until_it_is_saved(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    let mark = ("editor-tab-unsaved", 0_u64);
    assert!(!has(cx, window, mark));
    type_text(cx, window, "edit");
    assert!(has(cx, window, mark));
    press(cx, window, &primary("s"));
    assert!(!has(cx, window, mark));
}

#[gpui_kit::test]
fn three_panels_stay_inside_the_narrowest_window(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    click(cx, window, "toggle-browser");
    for width in [1280., 880., 720., 640.] {
        resize(cx, window, width);
        let panels = ["side-panel", "chat", "browser"];
        let [side, chat, browser] = super::bounds(cx, window, panels);
        assert!(browser.right() <= px(width), "{browser:?} in {width}");
        assert!(side.right() <= chat.left() && chat.right() <= browser.left());
        for panel in [side, chat, browser] {
            assert!(panel.size.width >= px(170.), "{panel:?} in {width}");
        }
    }
}
