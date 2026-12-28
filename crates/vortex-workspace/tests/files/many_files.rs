//! More open files than their strip has room for.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext, px, size};

use crate::project::*;

const FILES: usize = 14;

fn name(at: usize) -> String {
    format!("module_{}.txt", at + 10)
}

fn open(cx: &mut TestAppContext, window: AnyWindowHandle, at: usize) {
    press(cx, window, &primary("p"));
    type_text(cx, window, &name(at));
    press(cx, window, "enter");
}

/// Whether the tab of the file opened as the `at`th is in sight.
fn in_sight(cx: &mut TestAppContext, window: AnyWindowHandle, at: u64) -> bool {
    // What a frame measured moves the tabs in the next.
    for _ in 0..3 {
        has(cx, window, "editor-pane");
    }
    cx.update_window(window, |_, window, _| {
        let strip = window.find("editor-pane").bounds();
        let end = window.find("editor-all-files").bounds().left();
        let close = window.find(("close-editor-tab", at)).bounds();
        // The name is before it.
        close.left() >= strip.left() + px(60.) && close.right() <= end
    })
    .expect("window")
}

#[gpui_kit::test]
fn a_list_leads_to_the_files_out_of_sight(cx: &mut TestAppContext) {
    let dir = project();
    for at in 0..FILES {
        std::fs::write(dir.path().join(name(at)), name(at)).expect("write");
    }
    let (window, workspace) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    let shows = |cx: &mut TestAppContext, at: usize| {
        let path = cx.update(|cx| workspace.read(cx).active_file(cx));
        path.is_some_and(|path| path.ends_with(name(at)))
    };
    open(cx, window, 0);
    assert!(!has(cx, window, "editor-all-files"), "it fits");
    for at in 1..FILES {
        open(cx, window, at);
    }
    assert!(shows(cx, 13) && in_sight(cx, window, 13));
    click(cx, window, "editor-all-files");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.within("popup-menu").click(1_usize, cx);
    })
    .expect("window");
    cx.run_until_parked();
    assert!(shows(cx, 1) && in_sight(cx, window, 1));
    open(cx, window, 9);
    cx.simulate_window_resize(window, size(px(1000.), px(800.)));
    cx.run_until_parked();
    assert!(in_sight(cx, window, 9), "as it gets narrower");
}
