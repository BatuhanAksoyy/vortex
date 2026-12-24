//! The Codex app-server slash operations, played from a live capture.

#[cfg(test)]
mod common;

#[cfg(test)]
mod slash {
    use vortex_agent::{AgentEvent, SessionCommand, SessionInfo, TurnOutcome};
    use vortex_agent_codex::{Start, Translator};

    use super::common::{records, text, translate};

    fn ready(name: &str) -> SessionInfo {
        let ready = translate(name).into_iter().find_map(|event| match event {
            AgentEvent::Ready(info) => Some(info),
            _ => None,
        });
        ready.unwrap()
    }

    #[test]
    fn codex_with_no_sign_in_says_so_before_any_message() {
        let info = ready("signed_out");
        assert!(info.signed_out);
        assert_eq!(info.account, None);
        assert!(!ready("controls").signed_out);
    }

    #[test]
    fn codex_advertises_only_commands_that_run_in_chat() {
        let info = ready("controls");
        let names: Vec<_> = info
            .commands
            .iter()
            .map(|command| command.name.as_str())
            .collect();
        assert_eq!(
            names,
            ["model", "usage", "context", "new", "compact", "review"]
        );
    }

    #[test]
    fn slash_operations_report_compaction_and_review_results() {
        let events = translate("slash");
        assert!(events.contains(&AgentEvent::Compacting(true)));
        assert!(events.iter().any(|event| matches!(
            event, AgentEvent::Compacted(compaction) if !compaction.automatic && compaction.before > 0
        )));
        let output = text(&events);
        assert!(output.contains("Example text."), "{output}");
        assert_eq!(
            events.last(),
            Some(&AgentEvent::TurnEnded(TurnOutcome::Completed))
        );
    }

    #[test]
    fn slash_commands_send_the_requests_used_by_the_live_cli() {
        let mut translator = Translator::new(Start::default());
        for (dir, msg) in records("slash") {
            if dir == "out" {
                translator.on_line(&msg.to_string());
                continue;
            }
            match msg["method"].as_str() {
                Some("thread/compact/start") => assert_request(&mut translator, "/compact", &msg),
                Some("review/start") => assert_request(&mut translator, "/review", &msg),
                _ => {}
            }
            translator.on_sent(&msg.to_string());
        }
    }

    fn assert_request(translator: &mut Translator, command: &str, expected: &serde_json::Value) {
        let sent = translator.on_command(SessionCommand::Send(vortex_agent::Message {
            text: command.to_owned(),
            ..vortex_agent::Message::default()
        }));
        assert_eq!(sent.out[0]["method"], expected["method"]);
        assert_eq!(sent.out[0]["params"], expected["params"]);
    }
}
