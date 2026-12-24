//! Files shown as something other than their text.

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext};

use super::WAIT;
use crate::project::*;

fn open(cx: &mut TestAppContext, window: AnyWindowHandle, name: &str) {
    press(cx, window, &primary("p"));
    type_text(cx, window, name);
    press(cx, window, "enter");
}

async fn shows(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.wait_for(window, WAIT, move |window, _| window.try_find(id).is_some())
        .await;
}

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
<rect width="40" height="20" fill="#f00"/></svg>"##;

#[gpui_kit::test]
async fn a_picture_shows_with_its_size_and_zooms(cx: &mut TestAppContext) {
    let dir = project();
    std::fs::write(dir.path().join("logo.svg"), SVG).expect("write");
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open(cx, window, "logo.svg");
    shows(cx, window, "editor-image-bar").await;
    let facts = cx
        .update_window(window, |_, window, _| {
            window
                .find("editor-image-bar")
                .label()
                .map(ToString::to_string)
        })
        .expect("window");
    let facts = facts.expect("labelled");
    assert!(facts.starts_with("40 × 20 · SVG · "), "{facts}");
    click(cx, window, "image-zoom-in");
    click(cx, window, "image-whole");
    click(cx, window, "editor-toggle-preview");
    assert!(!has(cx, window, "editor-image"), "its source");
    click(cx, window, "editor-toggle-preview");
    click(cx, window, "image-attach");
    shows(cx, window, "chat-attachment-0").await;
}

#[gpui_kit::test]
async fn a_file_with_no_view_gets_a_tab_that_says_so(cx: &mut TestAppContext) {
    let dir = project();
    std::fs::write(dir.path().join("clip.mp4"), b"\0\0ftyp").expect("write");
    let (window, workspace) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open(cx, window, "clip.mp4");
    shows(cx, window, "editor-unshown").await;
    assert!(has(cx, window, "unshown-reveal"));
    let active = cx.update(|cx| workspace.read(cx).active_file(cx));
    assert!(active.is_some_and(|path| path.ends_with("clip.mp4")));
}

#[gpui_kit::test]
async fn find_in_a_preview_searches_the_source(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open(cx, window, "README.md");
    shows(cx, window, "editor-toggle-preview").await;
    click(cx, window, "editor-toggle-preview");
    assert!(has(cx, window, "editor-markdown"));
    press(cx, window, &primary("f"));
    assert!(!has(cx, window, "editor-markdown"), "the source");
}

#[gpui_kit::test]
async fn two_files_are_compared(cx: &mut TestAppContext) {
    let dir = project();
    std::fs::write(dir.path().join("one.txt"), "a\nb\n").expect("write");
    std::fs::write(dir.path().join("two.txt"), "a\nc\n").expect("write");
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    open(cx, window, "one.txt");
    press(cx, window, &primary("shift-p"));
    type_text(cx, window, "Compare Active File");
    press(cx, window, "enter");
    assert!(has(cx, window, "quick-open"));
    type_text(cx, window, "two.txt");
    press(cx, window, "enter");
    shows(cx, window, "editor-changes").await;
}
