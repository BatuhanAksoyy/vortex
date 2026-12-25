//! The rows of the conversations page: found by what was said, renamed,
//! deleted, and marked by harness.

use std::{path::Path, rc::Rc, time::Duration};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, ElementId, SharedString, TestAppContext};
use vortex_agent::{AgentBackend, PastMessage, PastSession, Pending, Session, SessionSpec, SignIn};
use vortex_chat::Backends;

use super::{has, open};
use crate::common::{Stored, click, labels, no_accounts, open_with, pick};

/// What a conversation's menu offers, by its place.
const RENAME: usize = 1;
const SELECT: usize = 2;
const DELETE: usize = 4;

fn choose(cx: &mut TestAppContext, window: AnyWindowHandle, row: &'static str, item: usize) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.right_click(ElementId::Name(SharedString::from(row)), cx);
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

fn count(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> usize {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all(id).len()
    })
    .expect("window")
}

fn told(backend: &Stored) -> Vec<String> {
    backend.1.lock().expect("told").clone()
}

#[gpui_kit::test]
fn a_conversation_is_found_by_what_was_said_in_it(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    click(cx, window, "chat-title");
    click(cx, window, "conversations-search");
    cx.update_window(window, |_, window, cx| window.input("queue", cx))
        .expect("window");
    cx.run_until_parked();
    assert_eq!(labels(cx, window, "Looking in what was said…"), 1);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert!(has(cx, window, "conversation-s-old"));
    assert!(!has(cx, window, "conversation-s-new"));
    assert_eq!(labels(cx, window, "Then retry the queue once more"), 1);

    // By its name, its harness and nothing said.
    click(cx, window, "conversations-search");
    let select_all = if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    };
    cx.update_window(window, |_, window, cx| {
        window.press(select_all, cx);
        window.input("claude build", cx);
    })
    .expect("window");
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert!(has(cx, window, "conversation-s-new"));
    assert!(!has(cx, window, "conversation-s-old"));
}

#[gpui_kit::test]
fn a_conversation_is_deleted_once_the_user_said_yes(cx: &mut TestAppContext) {
    let backend = Stored::default();
    let window = open(cx, backend.clone());
    pick(cx, window, "s-new");
    click(cx, window, "chat-title");
    choose(cx, window, "conversation-s-new", DELETE);
    assert!(!has(cx, window, "ok"), "it is open in a tab");
    choose(cx, window, "conversation-s-busy", DELETE);
    assert!(!has(cx, window, "ok"), "it is open in another program");

    choose(cx, window, "conversation-s-old", DELETE);
    click(cx, window, "cancel");
    assert_eq!(told(&backend), [""; 0]);
    choose(cx, window, "conversation-s-old", DELETE);
    click(cx, window, "ok");
    assert_eq!(told(&backend), ["delete s-old"]);
    assert!(!has(cx, window, "conversation-s-old"));
    assert!(has(cx, window, "conversation-s-named"));
}

#[gpui_kit::test]
fn several_conversations_are_deleted_together(cx: &mut TestAppContext) {
    let backend = Stored::default();
    let window = open(cx, backend.clone());
    click(cx, window, "chat-title");
    choose(cx, window, "conversation-s-new", SELECT);
    assert_eq!(labels(cx, window, "1 conversation selected"), 1);
    cx.update_window(window, |_, window, cx| window.press("escape", cx))
        .expect("window");
    cx.run_until_parked();
    assert_eq!(count(cx, window, "conversations-chosen"), 0);
    assert!(has(cx, window, "conversations-overlay"), "only let go of");

    choose(cx, window, "conversation-s-new", SELECT);
    click(cx, window, "conversation-s-busy");
    assert_eq!(labels(cx, window, "1 conversation selected"), 1, "in use");
    click(cx, window, "conversation-s-named");
    click(cx, window, "conversation-s-new");
    click(cx, window, "conversation-s-old");
    assert_eq!(labels(cx, window, "2 conversations selected"), 1);
    click(cx, window, "conversations-delete");
    click(cx, window, "ok");
    assert_eq!(told(&backend), ["delete s-old", "delete s-named"]);
    assert!(has(cx, window, "conversation-s-new"));
    assert!(!has(cx, window, "conversation-s-named"));
    assert_eq!(count(cx, window, "conversations-chosen"), 0);
}

#[gpui_kit::test]
fn a_conversation_is_renamed_in_the_list(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    click(cx, window, "chat-title");
    choose(cx, window, "conversation-s-old", RENAME);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.input("Release notes", cx);
        window.press("enter", cx);
    })
    .expect("window");
    cx.run_until_parked();
    assert_eq!(labels(cx, window, "Release notes"), 1);
    assert_eq!(labels(cx, window, "Plan the release"), 0);
}

#[gpui_kit::test]
fn the_list_says_when_a_harness_deletes_and_has_it_keep_longer(cx: &mut TestAppContext) {
    const NOTE: &str = "Claude Code deletes conversations not used for 5 days.";
    let backend = Stored::default();
    let window = open(cx, backend.clone());
    click(cx, window, "chat-title");
    assert_eq!(labels(cx, window, NOTE), 1);
    click(cx, window, "conversations-keep");
    assert_eq!(told(&backend), ["cleanupPeriodDays 365"]);
    assert_eq!(labels(cx, window, NOTE), 0);
}

/// Another harness, with one conversation of its own.
struct Other;

impl AgentBackend for Other {
    fn name(&self) -> &'static str {
        "opencode"
    }

    fn spawn(&self, _: SessionSpec) -> anyhow::Result<Session> {
        anyhow::bail!("starts nothing in this test")
    }

    fn sign_in(&self, _: Vec<(String, String)>) -> anyhow::Result<SignIn> {
        anyhow::bail!("no sign-in in this test")
    }

    fn past_sessions(&self, _: &Path) -> Pending<Vec<PastSession>> {
        let session = PastSession {
            id: "o-one".to_owned(),
            title: "Fix the build".to_owned(),
            updated_at: std::time::SystemTime::now(),
            open_elsewhere: false,
            agent: "opencode",
        };
        Box::pin(async move { Ok(vec![session]) })
    }

    fn past_messages(&self, _: &Path, _: &str) -> Pending<Vec<PastMessage>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

#[gpui_kit::test]
fn rows_and_tabs_say_whose_they_are_once_there_are_several(cx: &mut TestAppContext) {
    let alone = open(cx, Stored::default());
    click(cx, alone, "chat-title");
    assert_eq!(count(cx, alone, "conversation-harness"), 0, "one harness's");

    let backend = Rc::new(Stored::default());
    let folder = Some(env!("CARGO_MANIFEST_DIR").into());
    let offered = Backends::new(backend.clone(), vec![Rc::new(Other)]);
    let window = open_with(cx, (*backend).clone(), no_accounts(), folder, |it| {
        it.offering(offered)
    });
    click(cx, window, "chat-title");
    assert_eq!(count(cx, window, "conversation-harness"), 5);

    click(cx, window, "conversation-o-one");
    assert!(!has(cx, window, "chat-tab-harness"), "one tab");
    click(cx, window, "chat-split-right");
    pick(cx, window, "s-new");
    assert_eq!(count(cx, window, "chat-tab-harness"), 2);
}
