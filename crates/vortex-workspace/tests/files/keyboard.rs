//! The file list and the editor reached and left with keys alone.

use gpui_kit::{AnyWindowHandle, TestAppContext};

use super::open_readme;
use crate::project::*;

fn has_edits(cx: &mut TestAppContext, window: AnyWindowHandle) -> bool {
    press(cx, window, &primary("w"));
    let dirty = has(cx, window, "cancel-close");
    if dirty {
        click(cx, window, "cancel-close");
    }
    dirty
}

/// Presses Tab until `id` shows, and says whether it did.
fn tab_until(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    (0..60).any(|_| {
        press(cx, window, "tab");
        has(cx, window, id)
    })
}

#[gpui_kit::test]
fn the_files_key_gives_the_list_the_keyboard(cx: &mut TestAppContext) {
    let dir = project();
    let (window, workspace) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    let open = |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).active_file(cx));
    click(cx, window, "chat-composer");
    press(cx, window, &primary("shift-e"));
    for _ in 0..20 {
        if open(cx).is_some() {
            break;
        }
        press(cx, window, "down");
        press(cx, window, "enter");
    }
    assert!(open(cx).is_some(), "the arrows and Enter opened a file");
}

#[gpui_kit::test]
fn tab_passes_the_editor_without_changing_the_file(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    click(cx, window, "chat-composer");
    assert!(tab_until(cx, window, "editor-tab-hint"), "Tab got there");
    press(cx, window, "tab");
    assert!(!has(cx, window, "editor-tab-hint"), "and went on");
    assert!(tab_until(cx, window, "editor-tab-hint"), "round again");
    assert!(!has_edits(cx, window), "the file is as it was");
}

#[gpui_kit::test]
fn enter_has_tab_indent_in_an_editor_reached_with_it(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open_readme(cx, window);
    click(cx, window, "chat-composer");
    assert!(tab_until(cx, window, "editor-tab-hint"), "Tab got there");
    press(cx, window, "enter");
    assert!(!has(cx, window, "editor-tab-hint"));
    press(cx, window, "tab");
    assert!(has_edits(cx, window), "Tab wrote in the file");
}

#[gpui_kit::test]
fn a_closed_file_is_opened_again(cx: &mut TestAppContext) {
    let dir = project();
    let (window, workspace) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    let open = |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).active_file(cx));
    open_readme(cx, window);
    let readme = open(cx);
    assert!(readme.is_some());
    press(cx, window, &primary("w"));
    assert_eq!(open(cx), None);
    press(cx, window, &primary("shift-t"));
    assert_eq!(open(cx), readme);
}
