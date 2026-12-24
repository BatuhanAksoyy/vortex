//! What the tree does with a file beside opening it.

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, MouseButton, TestAppContext};

use super::WAIT;
use crate::project::*;

/// Right-clicks the row called `label` and chooses item `item` of its menu,
/// separators counted.
fn choose(cx: &mut TestAppContext, window: AnyWindowHandle, label: &str, item: usize) {
    use gpui_kit::test::{TestEventExt as _, TestQueryExt as _};
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let at = window.find_by_label(label).bounds().center();
        window.pointer_down(at, MouseButton::Right, cx);
        window.pointer_up(at, MouseButton::Right, cx);
    })
    .expect("window");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.within("popup-menu").click(item, cx);
    })
    .expect("window");
    cx.run_until_parked();
}

const ADD_TO_MESSAGE: usize = 3;

async fn shows(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.wait_for(window, WAIT, move |window, _| window.try_find(id).is_some())
        .await;
}

#[gpui_kit::test]
fn the_keys_go_on_with_the_file_that_was_pressed(cx: &mut TestAppContext) {
    let dir = project();
    let (window, workspace) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-files");
    click_label(cx, window, "README.md");
    assert!(cx.update(|cx| workspace.read(cx).active_file(cx)).is_some());
    press(cx, window, "delete");
    assert!(has(cx, window, "ok"), "it asks to delete the file");
    press(cx, window, "escape");
    press(cx, window, "f2");
    assert!(has(cx, window, "name-prompt-actions"), "it asks for a name");
    // The name is selected without its extension.
    type_text(cx, window, "GUIDE");
    press(cx, window, "enter");
    assert!(dir.path().join("GUIDE.md").is_file());
}

#[gpui_kit::test]
async fn a_file_is_added_to_the_message_from_its_menu(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-files");
    choose(cx, window, "README.md", ADD_TO_MESSAGE);
    shows(cx, window, "chat-attachment-0").await;
}

#[gpui_kit::test]
async fn a_row_is_dragged_onto_the_chat_or_into_a_folder(cx: &mut TestAppContext) {
    use gpui_kit::test::TestQueryExt as _;
    let dir = project();
    std::fs::write(dir.path().join("notes.txt"), "").expect("write");
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-files");
    let drag = |cx: &mut TestAppContext, from: &str, to: Option<&'static str>| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let from = window.find_by_label(from).bounds().center();
            let to = match to {
                Some(label) => window.find_by_label(label).bounds().center(),
                None => window.find("chat-composer").bounds().center(),
            };
            window.drag(from, to, cx);
        })
        .expect("window");
        cx.run_until_parked();
    };
    drag(cx, "notes.txt", None);
    shows(cx, window, "chat-attachment-0").await;
    drag(cx, "README.md", Some("src"));
    assert!(dir.path().join("README.md").is_file(), "not before a yes");
    press(cx, window, "enter");
    assert!(dir.path().join("src/README.md").is_file());
}
