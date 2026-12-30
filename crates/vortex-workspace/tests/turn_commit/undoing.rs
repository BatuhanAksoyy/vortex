//! What a turn changed, over the chat: put back and done again, looked at
//! on the Changes page, and asked about once a file was changed since.

use gpui_kit::TestAppContext;
use gpui_kit::test::{TestAppContextExt as _, TestQueryExt as _, TestWindowExt as _};

use super::{Chat, WAIT, WRITTEN, act, open, project, shown};

fn send(cx: &mut TestAppContext, chat: &Chat, said: &'static str) {
    act(cx, chat.window, |window, cx| {
        window.click("chat-composer", cx);
    });
    act(cx, chat.window, |window, cx| window.input(said, cx));
    act(cx, chat.window, |window, cx| window.press("enter", cx));
}

/// Sends `said`, which names the files the agent tells of editing, and ends
/// its turn, with the work done between.
fn turn(cx: &mut TestAppContext, chat: &Chat, said: &'static str, work: impl FnOnce()) {
    send(cx, chat, said);
    work();
    chat.end.send_blocking(()).expect("end the turn");
    cx.run_until_parked();
}

async fn labelled(cx: &mut TestAppContext, chat: &Chat, label: &'static str) {
    cx.wait_for(chat.window, WAIT, move |window, _| {
        window.try_find_by_label(label).is_some()
    })
    .await;
}

#[gpui_kit::test]
async fn a_turn_is_undone_and_done_again(cx: &mut TestAppContext) {
    let dir = project("{}");
    let (notes, mine) = (dir.path().join("notes.txt"), dir.path().join("mine.txt"));
    let chat = open(cx, dir.path(), WRITTEN);
    turn(cx, &chat, "write notes.txt and mine.txt", || {
        std::fs::write(&notes, "notes\n").expect("write");
        std::fs::write(&mine, "mine, edited\nand more\n").expect("write");
    });
    labelled(cx, &chat, "The turn changed 2 files").await;
    act(cx, chat.window, |window, cx| {
        window.click("chat-turn-undo", cx);
    });
    labelled(cx, &chat, "Undid the changes to 2 files").await;
    assert!(!notes.exists(), "the turn made it");
    let left = std::fs::read_to_string(&mine).expect("read");
    assert_eq!(left, "mine, edited\n", "the user's own edit stays");

    act(cx, chat.window, |window, cx| {
        window.click("chat-turn-redo", cx);
    });
    labelled(cx, &chat, "The turn changed 2 files").await;
    assert_eq!(std::fs::read_to_string(&notes).expect("read"), "notes\n");
}

#[gpui_kit::test]
async fn a_turns_changes_are_looked_at_and_put_away(cx: &mut TestAppContext) {
    let dir = project("{}");
    let notes = dir.path().join("notes.txt");
    let chat = open(cx, dir.path(), WRITTEN);
    turn(cx, &chat, "nothing", || ());
    let mut told = true;
    act(cx, chat.window, |window, _| {
        told = window.try_find("chat-turn").is_some();
    });
    assert!(!told, "a turn that changed nothing is not told of");
    turn(cx, &chat, "write notes.txt", || {
        std::fs::write(&notes, "a\n").expect("write");
    });
    shown(cx, &chat, "chat-turn").await;
    act(cx, chat.window, |window, cx| {
        window.click("chat-turn-files", cx);
    });
    act(cx, chat.window, |window, cx| {
        window.click(("chat-turn-file", 0usize), cx);
    });
    shown(cx, &chat, "editor-pane").await;
    act(cx, chat.window, |window, cx| {
        window.click("chat-turn-review", cx);
    });
    shown(cx, &chat, "git-commit-bar").await;
    act(cx, chat.window, |window, cx| {
        window.click("chat-turn-hide", cx);
    });
    cx.wait_for(chat.window, WAIT, |window, _| {
        window.try_find("chat-turn").is_none()
    })
    .await;
}

#[gpui_kit::test]
async fn a_file_changed_since_is_asked_about(cx: &mut TestAppContext) {
    let dir = project("{}");
    let notes = dir.path().join("notes.txt");
    let chat = open(cx, dir.path(), WRITTEN);
    turn(cx, &chat, "write notes.txt", || {
        std::fs::write(&notes, "a\n").expect("write");
    });
    shown(cx, &chat, "chat-turn").await;
    std::fs::write(&notes, "by hand\n").expect("write");
    act(cx, chat.window, |window, cx| {
        window.click("chat-turn-undo", cx);
    });
    shown(cx, &chat, "ok").await;
    assert_eq!(std::fs::read_to_string(&notes).expect("read"), "by hand\n");
    act(cx, chat.window, |window, cx| window.click("ok", cx));
    labelled(cx, &chat, "Undid the changes to 1 file").await;
    assert!(!notes.exists());
}

/// A message that waited is sent as the turn ends, and its own turn may be
/// over before the files were read.
#[gpui_kit::test(iterations = 12)]
async fn a_turn_is_told_of_though_the_next_one_ends_at_once(cx: &mut TestAppContext) {
    let dir = project("{}");
    let notes = dir.path().join("notes.txt");
    let chat = open(cx, dir.path(), WRITTEN);
    send(cx, &chat, "write some notes");
    send(cx, &chat, "are they good?");
    std::fs::write(&notes, "a\n").expect("write");
    for _ in 0..2 {
        chat.end.send_blocking(()).expect("end the turn");
    }
    cx.run_until_parked();
    labelled(cx, &chat, "The turn changed 1 file").await;
}

/// A command of the agent's may have changed a file, or somebody else.
#[gpui_kit::test]
async fn what_may_not_be_the_agents_is_asked_about(cx: &mut TestAppContext) {
    let dir = project("{}");
    let (notes, other) = (dir.path().join("notes.txt"), dir.path().join("other.txt"));
    let chat = open(cx, dir.path(), WRITTEN);
    let work = || {
        std::fs::write(&notes, "a\n").expect("write");
        std::fs::write(&other, "by hand\n").expect("write");
    };
    turn(cx, &chat, "write notes.txt", work);
    labelled(cx, &chat, "The turn changed 2 files").await;
    act(cx, chat.window, |window, cx| {
        window.click("chat-turn-undo", cx);
    });
    shown(cx, &chat, "undo-all").await;
    assert!(notes.exists() && other.exists(), "nothing is undone yet");
    act(cx, chat.window, |window, cx| window.press("enter", cx));
    labelled(cx, &chat, "Undid the changes to 1 file").await;
    assert!(!notes.exists() && other.exists());

    turn(cx, &chat, "nothing", || {
        std::fs::remove_file(&other).expect("remove");
    });
    labelled(cx, &chat, "The turn changed 1 file").await;
    act(cx, chat.window, |window, cx| {
        window.click("chat-turn-undo", cx);
    });
    shown(cx, &chat, "undo-all").await;
    act(cx, chat.window, |window, cx| window.click("undo-all", cx));
    labelled(cx, &chat, "Undid the changes to 1 file").await;
    assert!(other.exists());
}
