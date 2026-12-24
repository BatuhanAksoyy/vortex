//! One conversation and two windows: only one of them runs it.

use gpui_kit::TestAppContext;

use super::{has, last_resume, open};
use crate::common::{
    Stored, chats, click, labels, no_accounts, open_another, open_in, pick, spawned,
};

#[gpui_kit::test]
fn picking_a_conversation_of_another_window_shows_that_window(cx: &mut TestAppContext) {
    let backend = Stored::default();
    let first = open(cx, backend.clone());
    pick(cx, first, "s-new");
    let folder = Some(env!("CARGO_MANIFEST_DIR").into());
    let second = open_another(cx, backend.clone(), no_accounts(), folder, |it| it);
    click(cx, second, "chat-title");
    assert_eq!(labels(cx, second, "Open in another window"), 1);
    assert!(has(cx, second, "session-open-s-new"));

    let started = spawned(&backend);
    click(cx, second, "conversation-s-new");
    assert_eq!(spawned(&backend), started, "no second process runs it");
    let front = cx.update(|cx| cx.active_window());
    assert_eq!(front, Some(first));
    assert_eq!(chats(cx, first).len(), 1);
}

#[gpui_kit::test]
fn a_kept_tab_shown_by_another_window_is_not_opened_again(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("temp dir");
    let layouts = dir.path().join("layouts.json");
    let folder = Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    let backend = Stored::default();
    let kept = Some(layouts.clone());
    let first = open_in(cx, backend.clone(), kept, no_accounts(), folder.clone());
    pick(cx, first, "s-new");
    assert_eq!(last_resume(&backend).as_deref(), Some("s-new"));

    let started = spawned(&backend);
    let second = open_another(cx, backend.clone(), no_accounts(), folder, move |it| {
        it.keeping_layouts_in(layouts)
    });
    assert_eq!(chats(cx, second).len(), 1, "a new one in its place");
    let resumed = backend
        .0
        .borrow()
        .iter()
        .skip(started)
        .any(|spec| spec.resume.is_some());
    assert!(!resumed);
}
