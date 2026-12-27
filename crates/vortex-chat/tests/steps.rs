//! The agent's steps over the composer: how many are done, the list once
//! clicked, and gone when all are done.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod steps {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use vortex_agent::{AgentEvent, PastMessage, Step, StepState};

    use vortex_chat::Status;

    use super::common::Harness;

    /// Two steps, by their marks: `x>` is one done and one under way.
    fn steps(marks: &str) -> AgentEvent {
        let texts = ["Add queue.js", "Flush it when online"];
        let step = |(text, mark): (&str, char)| Step {
            text: text.to_owned(),
            state: match mark {
                'x' => StepState::Done,
                '>' => StepState::Running,
                _ => StepState::Pending,
            },
        };
        AgentEvent::Steps(texts.into_iter().zip(marks.chars()).map(step).collect())
    }

    fn said(harness: &Harness, cx: &mut TestAppContext, label: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find_by_label(label).is_some())
    }

    fn there(harness: &Harness, cx: &mut TestAppContext, id: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find(id).is_some())
    }

    #[gpui_kit::test]
    fn the_strip_counts_opens_and_goes_once_all_are_done(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        assert!(!there(&harness, cx, "chat-steps"));
        harness.type_and_send(cx, "add an offline queue");
        harness.emit(cx, steps(">."));
        assert!(said(&harness, cx, "0 of 2 steps done"));
        assert!(!there(&harness, cx, "chat-steps-list"));
        harness.with_window(cx, |window, cx| window.click("chat-steps-head", cx));
        assert!(there(&harness, cx, "chat-steps-list"));
        harness.emit(cx, steps("x>"));
        assert!(said(&harness, cx, "1 of 2 steps done"));
        harness.emit(cx, steps("xx"));
        assert!(!there(&harness, cx, "chat-steps"));
        assert_eq!(harness.status(cx), Status::Running, "steps end no turn");
        assert_eq!(harness.commands().len(), 1, "only the message was sent");
    }

    #[gpui_kit::test]
    fn put_away_it_comes_back_once_a_step_changes(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "add an offline queue");
        harness.emit(cx, steps(">."));
        harness.with_window(cx, |window, cx| window.click("chat-steps-hide", cx));
        assert!(!there(&harness, cx, "chat-steps"));
        harness.emit(cx, steps("x>"));
        assert!(there(&harness, cx, "chat-steps"));
        harness.emit(cx, AgentEvent::ConversationReset);
        assert!(
            !there(&harness, cx, "chat-steps"),
            "of the old conversation"
        );
    }

    #[gpui_kit::test]
    fn a_reopened_conversation_shows_where_it_stood(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let past = [">.", "x>"].map(|marks| PastMessage::Agent(steps(marks)));
        harness.script.borrow_mut().stored = vec![("s-9".into(), past.to_vec())];
        let view = harness.view.clone();
        harness.with_window(cx, move |window, cx| {
            let stored = vortex_chat::Stored {
                agent: "claude",
                id: "s-9",
                open_elsewhere: false,
            };
            view.update(cx, |view, cx| view.open_session(&stored, window, cx));
        });
        cx.run_until_parked();
        assert!(said(&harness, cx, "1 of 2 steps done"));
        let id = harness.view.entity_id();
        let meters = cx.update(|cx| harness.view.read(cx).remote_meters(id, cx));
        let steps = meters.iter().find(|it| it.name == "Steps").expect("told");
        assert_eq!(
            (steps.value.as_str(), steps.percent),
            ("1 of 2 steps done", Some(50))
        );
        assert_eq!(steps.notes, ["✓ Add queue.js", "▸ Flush it when online"]);
    }
}
