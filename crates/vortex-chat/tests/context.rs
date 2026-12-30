//! What the context panel offers once the window fills up: compacting it,
//! and going on in a new conversation told the latest messages.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod context {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use vortex_agent::{
        AgentEvent, BlockKey, ContextUsage, PermissionMode, SessionCommand, SessionInfo,
        SlashCommand, TurnOutcome,
    };
    use vortex_chat::Status;

    use super::common::Harness;

    fn fills(harness: &Harness, cx: &mut TestAppContext, percent: u64) {
        let usage = ContextUsage {
            used_tokens: percent * 2_000,
            max_tokens: 200_000,
            percent: Some(percent),
            categories: Vec::new(),
        };
        harness.emit(cx, AgentEvent::ContextUsage(usage));
    }

    /// A chat that was answered at some length.
    fn answered(cx: &mut TestAppContext, answer: &str) -> Harness {
        let harness = Harness::new(cx);
        harness.emit(
            cx,
            AgentEvent::Ready(SessionInfo {
                mode: PermissionMode::AskBeforeEdits,
                commands: vec![SlashCommand {
                    name: "compact".into(),
                    ..SlashCommand::default()
                }],
                ..SessionInfo::default()
            }),
        );
        harness.type_and_send(cx, "write the parser");
        let started = AgentEvent::Started {
            session_id: "s-1".into(),
            model: "claude-opus-5-5".into(),
            cli_version: None,
        };
        harness.emit(cx, started);
        let block = BlockKey {
            message_id: "m-1".into(),
            index: 0,
        };
        let text = answer.to_owned();
        harness.emit(cx, AgentEvent::TextDelta { block, text });
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        harness
    }

    fn click(harness: &Harness, cx: &mut TestAppContext, id: &'static str) {
        harness.with_window(cx, |window, cx| window.click(id, cx));
    }

    fn there(harness: &Harness, cx: &mut TestAppContext, id: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find(id).is_some())
    }

    #[gpui_kit::test]
    fn compacting_is_offered_once_the_window_fills_up(cx: &mut TestAppContext) {
        let harness = answered(cx, "Done.");
        fills(&harness, cx, 40);
        click(&harness, cx, "chat-context");
        assert!(!there(&harness, cx, "chat-context-compact"));
        fills(&harness, cx, 88);
        harness.commands();
        click(&harness, cx, "chat-context-compact");
        assert!(!there(&harness, cx, "chat-context-panel"));
        let sent = harness.commands();
        let compacts = |command: &SessionCommand| matches!(command, SessionCommand::Send(message) if message.text == "/compact");
        assert!(sent.iter().any(compacts), "{sent:?}");
        click(&harness, cx, "chat-context");
        harness.commands();
        click(&harness, cx, "chat-context-fresh");
        assert_eq!(harness.status(cx), Status::Running, "waits for the turn");
        assert!(there(&harness, cx, "chat-context-panel"));
    }

    fn told(cx: &mut TestAppContext, answer: &str, notice: &'static str) -> String {
        let harness = answered(cx, answer);
        fills(&harness, cx, 88);
        let spawned = harness.script.borrow().spawned;
        click(&harness, cx, "chat-context");
        click(&harness, cx, "chat-context-fresh");
        assert!(harness.with_window(cx, |window, _| {
            window.try_find_by_label(notice).is_some()
        }));
        let script = harness.script.borrow();
        assert_eq!(script.spawned, spawned + 1);
        let spec = script.last_spec.as_ref().expect("spawned");
        assert_eq!(spec.resume, None, "a conversation of its own");
        spec.handoff.clone().expect("told the conversation")
    }

    #[gpui_kit::test]
    fn a_new_conversation_takes_the_messages_along(cx: &mut TestAppContext) {
        let told = told(cx, "Done.", "Continued in a new session");
        assert!(told.contains("User: write the parser"), "{told}");
        assert!(told.contains("Assistant: Done."), "{told}");
    }

    #[gpui_kit::test]
    fn what_was_too_long_to_take_along_is_said(cx: &mut TestAppContext) {
        let notice = "Continued in a new session. It was too long to take along whole, so long \
                      messages were shortened";
        let long = format!("first {}last", "ş ".repeat(40_000));
        let told = told(cx, &long, notice);
        assert!(told.contains("User: write the parser"), "what was asked");
        assert!(told.contains("Assistant: first ") && told.contains("last\n"));
        assert!(told.len() < 25_000);
    }
}
