//! Editing by whole lines, and what Home, Copy and a typed bracket do.

use std::path::Path;

use gpui_kit::{AnyWindowHandle, TestAppContext};

use super::WAIT;
use crate::project::*;
use gpui_kit::test::TestAppContextExt as _;

/// `main.js` holding `text`, open with the cursor at its start.
fn editing(cx: &mut TestAppContext, root: &Path, text: &str) -> AnyWindowHandle {
    std::fs::write(root.join("main.js"), text).expect("write");
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    press(cx, window, &primary("p"));
    type_text(cx, window, "main.js");
    press(cx, window, "enter");
    window
}

async fn saved(cx: &mut TestAppContext, window: AnyWindowHandle, root: &Path, text: &'static str) {
    press(cx, window, &primary("s"));
    let file = root.join("main.js");
    cx.wait_for(window, WAIT, move |_, _| {
        std::fs::read_to_string(&file).is_ok_and(|on_disk| on_disk == text)
    })
    .await;
}

#[gpui_kit::test]
async fn lines_are_moved_commented_and_deleted_by_their_keys(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    let window = editing(cx, root, "one\n  two\nthree\n");
    press(cx, window, "down");
    press(cx, window, "alt-up");
    saved(cx, window, root, "  two\none\nthree\n").await;
    press(cx, window, &primary("/"));
    saved(cx, window, root, "  // two\none\nthree\n").await;
    press(cx, window, &primary("/"));
    press(cx, window, "alt-down");
    press(cx, window, "alt-down");
    saved(cx, window, root, "one\nthree\n  two\n").await;
    press(cx, window, &primary("shift-k"));
    saved(cx, window, root, "one\nthree\n").await;
    press(cx, window, &primary("z"));
    saved(cx, window, root, "one\nthree\n  two\n").await;
}

#[gpui_kit::test]
async fn home_copy_and_brackets_go_beyond_the_text_box(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    let window = editing(cx, root, "  let a = 1;\n");
    press(cx, window, "end");
    press(cx, window, "home");
    type_text(cx, window, "x");
    saved(cx, window, root, "  xlet a = 1;\n").await;
    press(cx, window, "backspace");
    press(cx, window, "home");
    press(cx, window, &primary("c"));
    press(cx, window, &primary("v"));
    saved(cx, window, root, "  let a = 1;\n  let a = 1;\n").await;
    // The second line's first word, in brackets.
    press(cx, window, "home");
    press(cx, window, &primary("d"));
    type_text(cx, window, "(");
    saved(cx, window, root, "  let a = 1;\n  (let) a = 1;\n").await;
}

#[gpui_kit::test]
async fn the_same_words_are_edited_together(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    let window = editing(cx, root, "send(a);\nsend(b);\nsend(c);\n");
    press(cx, window, &primary("d"));
    press(cx, window, &primary("d"));
    type_text(cx, window, "post");
    saved(cx, window, root, "post(a);\npost(b);\nsend(c);\n").await;
    // Several cursors keep the box's own Home.
    press(cx, window, "home");
    type_text(cx, window, "x");
    saved(cx, window, root, "xpost(a);\nxpost(b);\nsend(c);\n").await;
}

#[gpui_kit::test]
async fn a_line_is_gone_to_by_its_number(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    let window = editing(cx, root, "one\ntwo\nthree\n");
    assert!(has(cx, window, "status-place"));
    press(cx, window, "ctrl-g");
    assert!(has(cx, window, "quick-open"));
    type_text(cx, window, "3");
    press(cx, window, "enter");
    assert!(!has(cx, window, "quick-open"));
    type_text(cx, window, "x");
    saved(cx, window, root, "one\ntwo\nxthree\n").await;
    press(cx, window, &primary("p"));
    type_text(cx, window, "main.js:2");
    press(cx, window, "enter");
    type_text(cx, window, "y");
    saved(cx, window, root, "one\nytwo\nxthree\n").await;
}

#[gpui_kit::test]
async fn a_file_is_indented_as_it_already_is(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    let window = editing(cx, root, "a:\n\tb\n");
    press(cx, window, "tab");
    saved(cx, window, root, "\ta:\n\tb\n").await;
    assert!(has(cx, window, "status-indent"));
}
