//! A chat idle long enough lets its process go and starts it again on the
//! same conversation with the next message; work in the background keeps it
//! awake.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod sleep {
    use std::time::{Duration, SystemTime};

    use gpui_kit::{AppContext as _, TestAppContext};
    use vortex_agent::{AgentEvent, Scheduled, SessionCommand, TurnOutcome};
    use vortex_chat::Status;

    use super::common::Harness;

    const AFTER: Duration = Duration::from_mins(30);

    /// A chat that sleeps after `AFTER`, its conversation stored as `s-1`.
    fn started(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        cx.update(|cx| {
            harness
                .view
                .update(cx, |chat, cx| chat.set_sleep_after(Some(AFTER), cx));
        });
        harness.type_and_send(cx, "start");
        harness.emit(
            cx,
            AgentEvent::Started {
                session_id: "s-1".into(),
                model: "claude-opus-5-5".into(),
                cli_version: None,
            },
        );
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        harness
    }

    fn wait(cx: &mut TestAppContext, time: Duration) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    fn asleep(harness: &Harness, cx: &mut TestAppContext) -> bool {
        cx.update(|cx| harness.view.read(cx).is_asleep())
    }

    #[gpui_kit::test]
    fn an_idle_chat_sleeps_and_wakes_on_the_same_conversation(cx: &mut TestAppContext) {
        let harness = started(cx);
        wait(cx, Duration::from_mins(29));
        assert!(!asleep(&harness, cx), "not yet");
        wait(cx, Duration::from_mins(1));
        assert!(asleep(&harness, cx));
        harness.type_and_send(cx, "go on");
        assert_eq!(harness.status(cx), Status::Running);
        let sent = harness.commands();
        assert!(
            matches!(sent.as_slice(), [.., SessionCommand::Send(_)]),
            "{sent:?}"
        );
        let script = harness.script.borrow();
        assert_eq!(script.spawned, 2, "started again");
        let resumed = script
            .last_spec
            .as_ref()
            .and_then(|spec| spec.resume.clone());
        assert_eq!(resumed.as_deref(), Some("s-1"));
    }

    /// Codex names a conversation as it starts, before anything is said.
    #[gpui_kit::test]
    fn a_chat_with_nothing_said_wakes_on_a_new_conversation(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let id = |id: &str| AgentEvent::Started {
            session_id: id.into(),
            model: "gpt-5.5".into(),
            cli_version: None,
        };
        let resumed = || {
            let script = harness.script.borrow();
            let spec = script.last_spec.as_ref().expect("started");
            (script.spawned, spec.resume.clone())
        };
        let set_fast = |cx: &mut TestAppContext, fast: bool| {
            let window = harness.window;
            cx.update_window(window, |_, window, cx| {
                harness.view.update(cx, |chat, cx| {
                    let boosts = vortex_agent::Boosts {
                        fast,
                        ..Default::default()
                    };
                    chat.set_boosts(boosts, window, cx);
                });
            })
            .expect("window");
            cx.run_until_parked();
        };
        cx.update(|cx| {
            let chat = &harness.view;
            chat.update(cx, |chat, cx| chat.set_sleep_after(Some(AFTER), cx));
        });
        harness.emit(cx, id("t-1"));
        set_fast(cx, true);
        assert_eq!(resumed(), (2, None), "restarted");
        harness.emit(cx, id("t-2"));
        wait(cx, AFTER);
        assert!(asleep(&harness, cx));
        harness.type_and_send(cx, "hello");
        assert_eq!(resumed(), (3, None), "woken");
        harness.emit(cx, id("t-3"));
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        set_fast(cx, false);
        assert_eq!(resumed(), (4, Some("t-3".to_owned())), "spoken in");
    }

    #[gpui_kit::test]
    fn work_in_the_background_keeps_it_awake(cx: &mut TestAppContext) {
        let harness = started(cx);
        harness.emit(cx, AgentEvent::BackgroundTasks(1));
        wait(cx, AFTER * 2);
        assert!(!asleep(&harness, cx), "a shell command still runs");
        harness.emit(cx, AgentEvent::BackgroundTasks(0));
        wait(cx, AFTER);
        assert!(asleep(&harness, cx), "idle since it ended");
    }

    #[gpui_kit::test]
    fn what_the_agent_set_itself_for_later_keeps_it_awake(cx: &mut TestAppContext) {
        let harness = started(cx);
        harness.emit(cx, AgentEvent::Scheduled(Scheduled::Repeating));
        wait(cx, AFTER * 3);
        assert!(!asleep(&harness, cx), "it would never come");
        let due = SystemTime::now() + Duration::from_secs(3600);
        harness.emit(cx, AgentEvent::Scheduled(Scheduled::Until(due)));
        wait(cx, AFTER * 2);
        assert!(!asleep(&harness, cx));
        let passed = SystemTime::now();
        harness.emit(cx, AgentEvent::Scheduled(Scheduled::Until(passed)));
        wait(cx, AFTER);
        assert!(asleep(&harness, cx), "nothing is left to come");
    }
}
