//! Where the transcript stands: a message the user sends and a permission
//! the agent asks for come into view; what else arrives leaves the user where
//! they read.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod scrolling {
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{Context, Pixels, ScrollDelta, TestAppContext, Window, point, px};
    use serde_json::json;
    use vortex_agent::{
        AgentEvent, BlockKey, PastMessage, PermissionRequest, SessionCommand, ToolCall, TurnOutcome,
    };
    use vortex_chat::{ChatView, Status};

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

    /// A stored conversation of fifty questions, each with a long answer,
    /// opened at its end.
    fn long_conversation(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        let messages = (1..=50).flat_map(|turn| {
            let answer = AgentEvent::TextDelta {
                block: BlockKey {
                    message_id: format!("m-{turn}"),
                    index: 0,
                },
                text: format!("Answer {turn}.\n\n").repeat(12),
            };
            [
                PastMessage::User(format!("Question {turn}").into()),
                PastMessage::Agent(answer),
            ]
        });
        harness.script.borrow_mut().stored = vec![("s-long".into(), messages.collect())];
        let view = harness.view.clone();
        harness.with_window(cx, |window, cx| {
            let stored = vortex_chat::Stored {
                agent: "claude",
                id: "s-long",
                open_elsewhere: false,
            };
            view.update(cx, |view, cx| view.open_session(&stored, window, cx));
        });
        assert!(shows(&harness, cx, "Question 50"));
        harness
    }

    /// Whether the message `text` is in the transcript's view, not only
    /// pinned over it.
    fn shows(harness: &Harness, cx: &mut TestAppContext, text: &str) -> bool {
        harness.with_window(cx, |window, _| {
            let area = window.find("chat-transcript-area").bounds();
            let message = window.try_find_by_label(text);
            message.is_some_and(|it| area.contains(&it.bounds().center()))
        })
    }

    /// The questions in view, by where each is.
    fn questions(harness: &Harness, cx: &mut TestAppContext) -> Vec<(usize, Pixels)> {
        harness.with_window(cx, |window, _| {
            let area = window.find("chat-transcript-area").bounds();
            let found = (1..=50).filter_map(|turn| {
                let message = window.try_find_by_label(&format!("Question {turn}"))?;
                let top = message.bounds().top();
                (top < area.bottom()).then_some((turn, top))
            });
            found.collect()
        })
    }

    /// Runs `act` on the chat and lets as many frames pass as it asks for.
    fn moved(
        harness: &Harness,
        cx: &mut TestAppContext,
        act: impl FnOnce(&mut ChatView, &mut Context<ChatView>),
    ) {
        let chat = harness.view.clone();
        harness.with_window(cx, |_, cx| chat.update(cx, act));
        for _ in 0..8 {
            harness.with_window(cx, Window::render_frame);
        }
    }

    #[gpui_kit::test]
    fn the_scrollbar_dragged_to_the_top_shows_the_first_message(cx: &mut TestAppContext) {
        let harness = long_conversation(cx);
        harness.with_window(cx, |window, cx| {
            let area = window.find("chat-transcript-area").bounds();
            let at = |y| point(area.right() - px(5.), y);
            window.drag(at(area.bottom() - px(8.)), at(area.top()), cx);
        });
        assert!(shows(&harness, cx, "Question 1"));
    }

    #[gpui_kit::test]
    fn a_page_up_and_one_down_come_back_to_the_same_place(cx: &mut TestAppContext) {
        let harness = long_conversation(cx);
        moved(&harness, cx, ChatView::page_up);
        moved(&harness, cx, ChatView::page_up);
        let before = questions(&harness, cx);
        moved(&harness, cx, ChatView::page_up);
        assert_ne!(questions(&harness, cx), before);
        moved(&harness, cx, ChatView::page_down);
        assert_eq!(questions(&harness, cx), before);
    }

    #[gpui_kit::test]
    fn the_keys_go_between_the_users_messages_and_to_either_end(cx: &mut TestAppContext) {
        let harness = long_conversation(cx);
        moved(&harness, cx, ChatView::previous_message);
        moved(&harness, cx, ChatView::previous_message);
        moved(&harness, cx, ChatView::previous_message);
        assert!(shows(&harness, cx, "Question 48"));
        moved(&harness, cx, ChatView::next_message);
        assert!(shows(&harness, cx, "Question 49"));
        moved(&harness, cx, ChatView::go_to_start);
        assert!(shows(&harness, cx, "Question 1"));
        moved(&harness, cx, ChatView::go_to_end);
        assert!(shows(&harness, cx, "Question 50"));
    }
}
