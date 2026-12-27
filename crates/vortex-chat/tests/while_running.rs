//! A message sent while the agent works: it waits for the turn to end, is
//! steered into the turn, or is handed to a background subagent.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod while_running {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt;
    use vortex_agent::{AgentEvent, Message, SessionCommand, TurnOutcome};
    use vortex_chat::Status;

    use super::common::Harness;

    /// A chat whose agent works on "first".
    fn working(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "first");
        harness.commands();
        harness
    }

    fn in_transcript(harness: &Harness, cx: &mut TestAppContext, label: &str) -> bool {
        harness.with_window(cx, |window, _| {
            window
                .within("chat-transcript")
                .try_find_by_label(label)
                .is_some()
        })
    }

    fn waiting(harness: &Harness, cx: &mut TestAppContext) -> Vec<String> {
        cx.update(|cx| {
            let view = harness.view.read(cx);
            view.waiting().map(|m| m.text.clone()).collect()
        })
    }

    fn click(harness: &Harness, cx: &mut TestAppContext, id: &'static str) {
        harness.with_window(cx, |window, cx| window.click(id, cx));
    }

    /// What reached the agent, but for the refreshes a turn's end asks for.
    fn sent(harness: &Harness) -> Vec<SessionCommand> {
        let commands = harness.commands().into_iter();
        commands
            .filter(|command| !format!("{command:?}").starts_with("Refresh"))
            .collect()
    }

    fn end_turn(harness: &Harness, cx: &mut TestAppContext, outcome: TurnOutcome) {
        harness.emit(cx, AgentEvent::TurnEnded(outcome));
    }

    #[gpui_kit::test]
    fn a_message_waits_for_the_turn_and_then_starts_the_next(cx: &mut TestAppContext) {
        let harness = working(cx);
        harness.type_and_send(cx, "second");
        harness.type_and_send(cx, "third");
        assert_eq!(harness.commands(), [], "nothing reaches the agent yet");
        assert_eq!(waiting(&harness, cx), ["second", "third"]);
        assert!(harness.with_window(cx, |window, _| window.try_find("waiting-steer-1").is_some()));
        assert!(!in_transcript(&harness, cx, "second"));
        end_turn(&harness, cx, TurnOutcome::Completed);
        assert_eq!(sent(&harness), [SessionCommand::Send("second".into())]);
        assert_eq!(harness.status(cx), Status::Running, "the next turn");
        assert!(in_transcript(&harness, cx, "second"));
        assert_eq!(waiting(&harness, cx), ["third"], "it waits for that one");
        end_turn(&harness, cx, TurnOutcome::Completed);
        assert_eq!(sent(&harness), [SessionCommand::Send("third".into())]);
        assert_eq!(waiting(&harness, cx), Vec::<String>::new());
    }

    #[gpui_kit::test]
    fn waiting_actions_fit_and_work_in_a_narrow_chat(cx: &mut TestAppContext) {
        let harness = working(cx);
        harness.type_and_send(
            cx,
            "A long follow-up that should keep its controls visible in a split chat",
        );
        let width = |cx: &mut TestAppContext| {
            harness.with_window(cx, |window, _| {
                window.find("waiting-background-0").bounds().size.width
            })
        };
        let wide = width(cx);
        cx.simulate_window_resize(
            harness.window,
            gpui_kit::size(gpui_kit::px(280.), gpui_kit::px(700.)),
        );
        assert!(width(cx) < wide);
        harness.with_window(cx, |window, _| {
            let row = window.find("waiting-row-0").bounds();
            for id in [
                "waiting-steer-0",
                "waiting-background-0",
                "waiting-withdraw-0",
            ] {
                let button = window.find(id).bounds();
                assert!(button.left() >= row.left() && button.right() <= row.right());
            }
        });
        click(&harness, cx, "waiting-steer-0");
        assert!(in_transcript(
            &harness,
            cx,
            "A long follow-up that should keep its controls visible in a split chat"
        ));
    }

    #[gpui_kit::test]
    fn a_waiting_rows_actions_stay_with_the_same_message(cx: &mut TestAppContext) {
        let harness = working(cx);
        harness.type_and_send(cx, "second");
        harness.type_and_send(cx, "third");
        click(&harness, cx, "waiting-withdraw-0");
        assert_eq!(waiting(&harness, cx), ["third"]);
        click(&harness, cx, "waiting-steer-1");
        assert_eq!(harness.commands(), [SessionCommand::Steer("third".into())]);
    }

    #[gpui_kit::test]
    fn steer_sends_into_the_running_turn(cx: &mut TestAppContext) {
        let harness = working(cx);
        harness.type_and_send(cx, "second");
        harness.type_and_send(cx, "third");
        click(&harness, cx, "waiting-steer-1");
        assert_eq!(harness.commands(), [SessionCommand::Steer("third".into())]);
        assert!(in_transcript(&harness, cx, "third"));
        assert_eq!(waiting(&harness, cx), ["second"]);
        assert_eq!(harness.status(cx), Status::Running, "not stopped");
    }

    #[gpui_kit::test]
    fn run_in_background_is_worded_for_the_agent_and_shown_as_typed(cx: &mut TestAppContext) {
        let harness = working(cx);
        harness.type_and_send(cx, "check the logs");
        click(&harness, cx, "waiting-background-0");
        let commands = harness.commands();
        let [SessionCommand::Steer(Message { text, .. })] = commands.as_slice() else {
            panic!("one steered message: {commands:?}");
        };
        assert!(text.contains("subagent") && text.ends_with("check the logs"));
        assert!(in_transcript(&harness, cx, "check the logs"));
        assert_eq!(harness.status(cx), Status::Running, "not stopped");
    }

    #[gpui_kit::test]
    fn a_waiting_message_is_taken_back_into_the_box(cx: &mut TestAppContext) {
        let harness = working(cx);
        harness.type_and_send(cx, "second");
        click(&harness, cx, "waiting-withdraw-0");
        assert_eq!(waiting(&harness, cx), Vec::<String>::new());
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        assert_eq!(waiting(&harness, cx), ["second"], "it was in the box");
    }

    #[gpui_kit::test]
    fn an_edited_message_goes_back_to_its_place(cx: &mut TestAppContext) {
        let harness = working(cx);
        for message in ["one", "two", "three"] {
            harness.type_and_send(cx, message);
        }
        click(&harness, cx, "waiting-words-1");
        assert_eq!(waiting(&harness, cx), ["one", "three"]);
        harness.type_and_send(cx, "!");
        assert_eq!(waiting(&harness, cx), ["one", "two!", "three"]);
        harness.type_and_send(cx, "four");
        assert_eq!(waiting(&harness, cx), ["one", "two!", "three", "four"]);

        click(&harness, cx, "waiting-words-2");
        end_turn(&harness, cx, TurnOutcome::Completed);
        harness.type_and_send(cx, "!");
        assert_eq!(waiting(&harness, cx), ["two!", "three!", "four"]);
    }

    #[gpui_kit::test]
    fn waiting_messages_change_places(cx: &mut TestAppContext) {
        let harness = working(cx);
        for message in ["one", "two", "three"] {
            harness.type_and_send(cx, message);
        }
        harness.with_window(cx, |window, cx| {
            window.drag_to("waiting-words-0", "waiting-words-2", cx);
        });
        assert_eq!(waiting(&harness, cx), ["two", "three", "one"]);
        harness
            .view
            .update(cx, |chat, cx| chat.move_waiting(2, 0, cx));
        assert_eq!(waiting(&harness, cx), ["three", "two", "one"]);
    }

    #[gpui_kit::test]
    fn a_stopped_turn_sends_what_waited(cx: &mut TestAppContext) {
        let harness = working(cx);
        harness.type_and_send(cx, "second");
        harness.with_window(cx, |window, cx| window.press("escape", cx));
        assert_eq!(harness.commands(), [SessionCommand::Interrupt]);
        end_turn(&harness, cx, TurnOutcome::Interrupted);
        assert_eq!(sent(&harness), [SessionCommand::Send("second".into())]);
    }

    #[gpui_kit::test]
    fn when_the_agent_exits_what_waited_goes_back_into_the_box(cx: &mut TestAppContext) {
        let harness = working(cx);
        harness.type_and_send(cx, "second");
        harness.emit(cx, AgentEvent::Exited { error: None });
        assert_eq!(waiting(&harness, cx), Vec::<String>::new());
        let commands = harness.commands();
        assert!(
            !commands
                .iter()
                .any(|c| matches!(c, SessionCommand::Send(_))),
            "{commands:?}"
        );
    }
}
