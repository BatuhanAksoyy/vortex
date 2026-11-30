//! A message sent while the agent works: asked about, queued for the
//! agent's next step, sent once the turn is stopped, or handed to a
//! background subagent.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod while_running {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::{TestQueryExt, TestWindowExt};
    use vortex_agent::{AgentEvent, SessionCommand, TurnOutcome};
    use vortex_chat::{Status, WhileRunning};

    use super::common::Harness;

    /// A chat whose agent works on "first".
    fn working(cx: &mut TestAppContext, how: Option<WhileRunning>) -> Harness {
        let harness = Harness::new(cx);
        if let Some(how) = how {
            cx.update(|cx| {
                harness
                    .view
                    .update(cx, |view, cx| view.set_while_running(how, false, cx));
            });
        }
        harness.type_and_send(cx, "first");
        harness.commands();
        harness
    }

    fn shown(harness: &Harness, cx: &mut TestAppContext, label: &str) -> bool {
        harness.with_window(cx, |window, _| window.try_find_by_label(label).is_some())
    }

    fn asking(harness: &Harness, cx: &mut TestAppContext) -> bool {
        harness.with_window(cx, |window, _| window.try_find("while-running").is_some())
    }

    #[gpui_kit::test]
    fn the_chat_asks_and_a_second_enter_queues_the_message(cx: &mut TestAppContext) {
        let harness = working(cx, None);
        harness.type_and_send(cx, "second");
        assert!(asking(&harness, cx));
        assert_eq!(harness.commands(), [], "nothing sent before the choice");
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        assert!(!asking(&harness, cx));
        assert_eq!(harness.commands(), [SessionCommand::Send("second".into())]);
        assert!(shown(&harness, cx, "second"));
        assert_eq!(harness.status(cx), Status::Running, "the turn goes on");
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        assert_eq!(harness.status(cx), Status::Idle, "one turn answers both");
    }

    #[gpui_kit::test]
    fn escape_closes_the_question_and_keeps_the_turn(cx: &mut TestAppContext) {
        let harness = working(cx, None);
        harness.type_and_send(cx, "second");
        harness.with_window(cx, |window, cx| window.press("escape", cx));
        assert!(!asking(&harness, cx));
        assert_eq!(harness.commands(), [], "not stopped");
        assert!(!shown(&harness, cx, "second"));
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        assert!(asking(&harness, cx), "the message stayed in the box");
    }

    #[gpui_kit::test]
    fn stop_and_send_sends_once_the_turn_has_stopped(cx: &mut TestAppContext) {
        let harness = working(cx, None);
        harness.type_and_send(cx, "second");
        harness.with_window(cx, |window, cx| window.click("while-running-interrupt", cx));
        assert_eq!(harness.commands(), [SessionCommand::Interrupt]);
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Interrupted));
        let sent: Vec<SessionCommand> = (harness.commands().into_iter())
            .filter(|command| matches!(command, SessionCommand::Send(_)))
            .collect();
        assert_eq!(sent, [SessionCommand::Send("second".into())]);
        assert_eq!(harness.status(cx), Status::Running, "the next turn");
        assert!(shown(&harness, cx, "second"));
    }

    #[gpui_kit::test]
    fn a_subagent_message_is_worded_for_the_agent_and_shown_as_typed(cx: &mut TestAppContext) {
        let harness = working(cx, Some(WhileRunning::Subagent));
        harness.type_and_send(cx, "check the logs");
        let commands = harness.commands();
        let [SessionCommand::Send(sent)] = commands.as_slice() else {
            panic!("one message: {commands:?}");
        };
        assert!(sent.text.contains("subagent") && sent.text.ends_with("check the logs"));
        assert!(shown(&harness, cx, "check the logs"));
        assert_eq!(harness.status(cx), Status::Running, "not stopped");
    }

    #[gpui_kit::test]
    fn unasked_the_setting_decides(cx: &mut TestAppContext) {
        let harness = working(cx, Some(WhileRunning::Interrupt));
        harness.type_and_send(cx, "second");
        assert!(!asking(&harness, cx));
        assert_eq!(harness.commands(), [SessionCommand::Interrupt]);
    }
}
