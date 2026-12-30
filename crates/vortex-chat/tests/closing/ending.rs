//! The agent's process, which gets the time to end what it started.

use std::{
    path::Path,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use gpui_kit::{AppContext as _, TestAppContext};
use vortex_agent::{AgentBackend, PastMessage, PastSession, Pending, Session, SessionSpec, SignIn};

use super::super::common::Harness;

/// Its processes count themselves once they ended by themselves.
struct Tidy(Arc<AtomicUsize>);

impl AgentBackend for Tidy {
    fn name(&self) -> &'static str {
        "codex"
    }

    fn spawn(&self, _: SessionSpec) -> anyhow::Result<Session> {
        let (event_tx, events) = async_channel::unbounded();
        let (commands, asked) = async_channel::unbounded();
        let ended = self.0.clone();
        Ok(Session {
            pid: None,
            events,
            commands,
            driver: Box::pin(async move {
                let _events = event_tx;
                while asked.recv().await.is_ok() {}
                ended.fetch_add(1, Ordering::Relaxed);
            }),
        })
    }

    fn sign_in(&self, _: Vec<(String, String)>) -> anyhow::Result<SignIn> {
        anyhow::bail!("no sign-in in this test")
    }

    fn past_sessions(&self, _: &Path) -> Pending<Vec<PastSession>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn past_messages(&self, _: &Path, _: &str) -> Pending<Vec<PastMessage>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

#[gpui_kit::test]
fn a_process_ends_by_itself_when_its_chat_lets_it_go(cx: &mut TestAppContext) {
    let ended = Arc::new(AtomicUsize::new(0));
    let harness = Harness::with(cx, Some(Rc::new(Tidy(ended.clone()))));
    let view = harness.view.clone();
    harness.with_window(cx, |window, cx| {
        view.update(cx, |chat, cx| chat.use_agent("codex", window, cx));
    });
    assert_eq!(ended.load(Ordering::Relaxed), 0);
    let view = harness.view.clone();
    harness.with_window(cx, |window, cx| {
        view.update(cx, |chat, cx| chat.new_conversation(window, cx));
    });
    cx.run_until_parked();
    assert_eq!(ended.load(Ordering::Relaxed), 1, "the first one");
    cx.quit();
    assert_eq!(ended.load(Ordering::Relaxed), 2, "with the app");
}

#[gpui_kit::test]
fn a_chat_that_ran_a_turn_is_let_go(cx: &mut TestAppContext) {
    let harness = Harness::new(cx);
    harness.type_and_send(cx, "hello");
    harness.emit(
        cx,
        vortex_agent::AgentEvent::TurnEnded(vortex_agent::TurnOutcome::Completed),
    );
    let (window, view) = (harness.window, harness.view.downgrade());
    harness.with_window(cx, |_, _| {});
    drop(harness);
    cx.update_window(window, |_, window, _| window.remove_window())
        .expect("window");
    cx.run_until_parked();
    assert!(view.upgrade().is_none());
}
