//! The next prompt the agent predicts, offered in the empty composer.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod suggestion {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt;

    use vortex_agent::{AgentEvent, SessionCommand, SessionInfo};
    use vortex_chat::Status;

    use super::common::Harness;

    fn started() -> AgentEvent {
        AgentEvent::Started {
            session_id: "s".into(),
            model: "claude-opus-5-5".into(),
            cli_version: None,
        }
    }

    #[gpui_kit::test]
    fn tab_takes_the_message_the_agent_predicts(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, AgentEvent::Ready(SessionInfo::default()));
        harness.emit(cx, started());
        harness.commands();
        harness.emit(cx, AgentEvent::PromptSuggestion("run the tests".into()));
        harness.with_window(cx, |window, cx| window.click("chat-composer", cx));
        harness.with_window(cx, |window, cx| window.press("tab", cx));
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        let sent = harness.commands();
        assert!(
            matches!(&sent[..], [SessionCommand::Send(message), ..] if message.text == "run the tests"),
            "{sent:?}"
        );
    }

    #[gpui_kit::test]
    fn a_cleared_typo_brings_the_prediction_back(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, AgentEvent::Ready(SessionInfo::default()));
        harness.emit(cx, started());
        harness.emit(cx, AgentEvent::PromptSuggestion("run the tests".into()));
        harness.commands();
        harness.with_window(cx, |window, cx| window.click("chat-composer", cx));
        harness.with_window(cx, |window, cx| window.input("n", cx));
        harness.with_window(cx, |window, cx| window.press("backspace", cx));
        harness.with_window(cx, |window, cx| window.press("tab", cx));
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        let sent = harness.commands();
        assert!(
            matches!(&sent[..], [SessionCommand::Send(message), ..] if message.text == "run the tests"),
            "{sent:?}"
        );
        harness.with_window(cx, |window, cx| window.press("tab", cx));
    }

    #[gpui_kit::test]
    fn sending_typed_text_drops_the_prediction(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, AgentEvent::Ready(SessionInfo::default()));
        harness.emit(cx, started());
        harness.emit(cx, AgentEvent::PromptSuggestion("run the tests".into()));
        harness.commands();
        harness.type_and_send(cx, "no");
        let sent = harness.commands();
        assert!(
            matches!(&sent[..], [SessionCommand::Send(message), ..] if message.text == "no"),
            "{sent:?}"
        );
        harness.with_window(cx, |window, cx| window.press("tab", cx));
        assert_eq!(harness.status(cx), Status::Running);
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        assert_eq!(harness.commands(), []);
    }
}
