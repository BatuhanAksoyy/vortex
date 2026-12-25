//! Searching the project's text and going through what was found.

use std::time::Duration;

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, TestAppContext};

use super::super::project::*;

/// Waits until the results come to `what`.
async fn found(cx: &mut TestAppContext, window: AnyWindowHandle, what: &'static str) {
    cx.wait_for(window, Duration::from_secs(5), move |window, _| {
        let said = window.find_all("search-summary");
        said.iter().any(|said| said.label() == Some(what))
    })
    .await;
}

#[gpui_kit::test]
async fn the_arrows_and_enter_go_to_a_match(cx: &mut TestAppContext) {
    let dir = project();
    let root = vortex_sys::canonical(dir.path()).expect("canonical root");
    std::fs::write(root.join("a.ts"), "id id\nx\nlet id\n").expect("write");
    let (window, workspace) = open_workspace(cx, root.clone());
    let window = window.into();
    click(cx, window, "activity-search");
    type_text(cx, window, "id");
    found(cx, window, "3 results on 2 lines in 1 file.").await;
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

#[gpui_kit::test]
async fn what_is_found_is_replaced_and_put_back(cx: &mut TestAppContext) {
    let dir = project();
    let root = vortex_sys::canonical(dir.path()).expect("canonical root");
    std::fs::write(root.join("a.ts"), "id idea\n").expect("write");
    std::fs::write(root.join("b.rs"), "let id;\n").expect("write");
    let (window, _) = open_workspace(cx, root.clone());
    let window = window.into();
    click(cx, window, "activity-search");
    type_text(cx, window, "id");
    found(cx, window, "3 results on 2 lines in 2 files.").await;
    click(cx, window, "search-whole-word");
    found(cx, window, "2 results on 2 lines in 2 files.").await;

    click(cx, window, "search-toggle-replace");
    click_label(cx, window, "Replace with");
    type_text(cx, window, "name");
    click(cx, window, "search-replace-all");
    click(cx, window, "ok");
    found(cx, window, "No results.").await;
    let read = |file: &str| std::fs::read_to_string(root.join(file)).expect("read");
    assert_eq!(read("a.ts"), "name idea\n");
    assert_eq!(read("b.rs"), "let name;\n");

    click(cx, window, "search-undo-replace");
    found(cx, window, "2 results on 2 lines in 2 files.").await;
    assert_eq!(read("a.ts"), "id idea\n");
    assert!(!has(cx, window, "search-undo-replace"));
}

#[gpui_kit::test]
async fn a_search_is_kept_to_some_files_and_goes_to_the_agent(cx: &mut TestAppContext) {
    let dir = project();
    let root = vortex_sys::canonical(dir.path()).expect("canonical root");
    std::fs::write(root.join("a.ts"), "one two\n").expect("write");
    std::fs::write(root.join("b.rs"), "one\n").expect("write");
    let (window, _) = open_workspace(cx, root);
    let window = window.into();
    click(cx, window, "activity-search");
    type_text(cx, window, "o.e");
    found(cx, window, "No results.").await;
    click(cx, window, "search-pattern");
    found(cx, window, "2 results on 2 lines in 2 files.").await;
    click_label(cx, window, "In files");
    type_text(cx, window, "!*.rs");
    found(cx, window, "1 result on 1 line in 1 file.").await;

    click(cx, window, ("search-file", 0_usize));
    assert!(!has(cx, window, ("search-hit", 0_usize)), "folded");
    click(cx, window, ("search-file", 0_usize));
    assert!(has(cx, window, ("search-hit", 0_usize)));

    click(cx, window, "search-to-message");
    let attached = super::says(cx, window, "chat-attachment-0");
    assert_eq!(attached, ["Search: o.e"]);

    click_label(cx, window, "Search in files");
    type_text(cx, window, "(");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        let said = window.find_all("search-summary");
        said.iter().any(|said| {
            said.label()
                .is_some_and(|said| said.contains("Not a valid pattern"))
        })
    })
    .await;
}
