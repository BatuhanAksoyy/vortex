//! What the Files page had open comes back at the next start.

use std::time::Duration;

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, TestAppContext};

use super::WAIT;
use crate::project::*;

#[gpui_kit::test]
async fn open_files_and_folders_come_back(cx: &mut TestAppContext) {
    let dir = project();
    std::fs::write(dir.path().join("notes.txt"), "").expect("write");
    let root = vortex_sys::canonical(dir.path()).expect("canonical root");
    let data = tempfile::tempdir().expect("data dir");
    let (window, _) = open_workspace_keeping(cx, root.clone(), Some(data.path()));
    let window = window.into();
    click(cx, window, "activity-files");
    click_label(cx, window, "notes.txt");
    click_label(cx, window, "src");
    click_label(cx, window, "main.rs");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    std::fs::remove_file(root.join("notes.txt")).expect("remove");

    let (again, workspace) = open_workspace_keeping(cx, root.clone(), Some(data.path()));
    let again = again.into();
    let main = root.join("src/main.rs");
    cx.wait_for(again, WAIT, move |_, cx| {
        workspace.read(cx).active_file(cx).as_ref() == Some(&main)
    })
    .await;
    cx.wait_for(again, WAIT, |window, _| {
        window.try_find("editor-pane").is_some()
    })
    .await;
    let tabs =
        |window: &gpui_kit::Window, id: u64| window.try_find(("close-editor-tab", id)).is_some();
    let shown = cx
        .update_window(again, |_, window, cx| {
            window.render_frame(cx);
            [tabs(window, 0), tabs(window, 1)]
        })
        .expect("window");
    assert_eq!(shown, [true, false], "but for the one that is gone");
}
