//! Searching the project's text and going through what was found.

use std::time::Duration;

use gpui_kit::TestAppContext;
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};

use super::super::project::*;

#[gpui_kit::test]
async fn the_arrows_and_enter_go_to_a_match(cx: &mut TestAppContext) {
    let dir = project();
    let root = vortex_sys::canonical(dir.path()).expect("canonical root");
    std::fs::write(root.join("a.ts"), "id id\nx\nlet id\n").expect("write");
    let (window, workspace) = open_workspace(cx, root.clone());
    let window = window.into();
    click(cx, window, "activity-search");
    type_text(cx, window, "id");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window
            .find_all("search-summary")
            .iter()
            .any(|summary| summary.label() == Some("3 results on 2 lines in 1 file."))
    })
    .await;
    press(cx, window, "down");
    press(cx, window, "down");
    press(cx, window, "enter");
    cx.run_until_parked();
    let active = cx.update(|cx| workspace.read(cx).active_file(cx));
    assert_eq!(active, Some(root.join("a.ts")));
    // Opening reads the file first, and shows the match over two frames.
    cx.executor().timer(Duration::from_millis(300)).await;
    cx.run_until_parked();

    // The match is selected, so what is typed takes its place.
    type_text(cx, window, "name");
    press(cx, window, &primary("s"));
    cx.wait_for(window, Duration::from_secs(5), move |_, _| {
        std::fs::read_to_string(root.join("a.ts")).expect("read") == "id id\nx\nlet name\n"
    })
    .await;
}
