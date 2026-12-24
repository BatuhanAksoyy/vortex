//! Where the transcript stands: a message the user sends and a permission
//! the agent asks for come into view; what else arrives leaves the user where
//! they read.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod scrolling {
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{ScrollDelta, TestAppContext, point, px};
    use serde_json::json;
    use vortex_agent::{AgentEvent, PermissionRequest, SessionCommand, ToolCall, TurnOutcome};
    use vortex_chat::Status;

    use super::common::Harness;

    fn call(harness: &Harness, cx: &mut TestAppContext, id: &str) {
        let call = ToolCall {
            id: id.into(),
            parent: None,
            name: "Bash".into(),
            input: json!({ "command": id }),
        };
        harness.emit(cx, AgentEvent::ToolCall(call));
    }

    fn end_turn(harness: &Harness, cx: &mut TestAppContext) {
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
    }

    /// A chat whose first turn is longer than the window, scrolled up to its
    /// start.
    fn reading_back(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "Fix the build");
        for step in 0..80 {
            call(&harness, cx, &format!("step {step}"));
        }
        end_turn(&harness, cx);
        scroll_up(&harness, cx);
        assert!(at_top(&harness, cx));
        harness
    }

    fn scroll_up(harness: &Harness, cx: &mut TestAppContext) {
        harness.with_window(cx, |window, cx| {
            let up = ScrollDelta::Pixels(point(px(0.), px(100_000.)));
            window.scroll("chat-transcript-area", up, cx);
        });
    }

    /// Whether the first message's own box shows.
    fn at_top(harness: &Harness, cx: &mut TestAppContext) -> bool {
        harness.with_window(cx, |window, _| {
            window.try_find_by_label("Fix the build").is_some()
        })
    }

    /// The row of the newest tool call on screen.
    fn newest_call(harness: &Harness, cx: &mut TestAppContext) -> Option<u64> {
        harness.with_window(cx, |window, _| {
            let area = window.find("chat-transcript-area").bounds();
            (0..200_u64).rev().find(|id| {
                let row = window.try_find(("tool", *id));
                row.is_some_and(|row| row.bounds().bottom() <= area.bottom())
            })
        })
    }

    #[gpui_kit::test]
    fn sending_goes_to_the_message_sent(cx: &mut TestAppContext) {
        let harness = reading_back(cx);
        harness.type_and_send(cx, "Now the tests");
        assert!(harness.with_window(cx, |window, _| {
            window.try_find_by_label("Now the tests").is_some()
        }));
    }

    #[gpui_kit::test]
    fn an_asked_permission_brings_its_call_into_view(cx: &mut TestAppContext) {
        let harness = reading_back(cx);
        harness.type_and_send(cx, "Now the tests");
        call(&harness, cx, "npm test");
        let asked = newest_call(&harness, cx);
        scroll_up(&harness, cx);
        call(&harness, cx, "npm run lint");
        assert!(at_top(&harness, cx), "steps leave the user where they read");
        let request = PermissionRequest {
            subagent: None,
            id: "req-1".into(),
            tool: "Bash".into(),
            input: json!({ "command": "npm run lint" }),
            description: None,
            remember: None,
            questions: Vec::new(),
        };
        harness.emit(cx, AgentEvent::PermissionRequest(request));
        assert!(newest_call(&harness, cx) > asked);
    }

    #[gpui_kit::test]
    fn a_waiting_message_that_goes_out_later_moves_nothing(cx: &mut TestAppContext) {
        let harness = reading_back(cx);
        harness.type_and_send(cx, "Now the tests");
        harness.type_and_send(cx, "And the docs");
        scroll_up(&harness, cx);
        harness.commands();
        end_turn(&harness, cx);
        let sent = SessionCommand::Send("And the docs".into());
        assert!(harness.commands().contains(&sent), "it went out");
        assert_eq!(harness.status(cx), Status::Running);
        assert!(at_top(&harness, cx));
    }
}
