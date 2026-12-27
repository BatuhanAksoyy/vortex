//! What the CLI says as things go wrong, replayed from a session with a
//! stand-in for the server.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod trouble {
    use vortex_agent::{AgentEvent, RetryCause, TurnOutcome};
    use vortex_agent_claude::Translator;

    use super::common::output_lines;

    fn events(name: &str) -> Vec<AgentEvent> {
        let mut translator = Translator::default();
        output_lines(name)
            .iter()
            .flat_map(|line| translator.on_line(line))
            .collect()
    }

    #[test]
    fn a_server_that_does_not_answer_is_told_while_the_cli_asks_again() {
        let events = events("trouble");
        let causes: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::Retrying(retry) => Some((retry.cause, retry.attempt, retry.of)),
                _ => None,
            })
            .collect();
        let expected = [
            (RetryCause::Busy, 1, Some(1)),
            (RetryCause::SignIn, 1, Some(1)),
        ];
        assert_eq!(causes, expected);
    }

    #[test]
    fn what_did_not_load_is_told_once() {
        let events = events("trouble");
        let warnings: Vec<&str> = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::Warning(told) => Some(told.as_str()),
                _ => None,
            })
            .collect();
        let [told] = warnings.as_slice() else {
            panic!("{warnings:?}");
        };
        assert!(told.contains("the MCP server linear"), "{told}");
        assert!(told.contains("/nonexistent/release-notes"), "{told}");
    }

    #[test]
    fn a_hooks_word_to_the_user_reaches_them() {
        let note = AgentEvent::Note("UserPromptSubmit says: the disk is nearly full".into());
        assert!(events("trouble").contains(&note));
    }

    #[test]
    fn a_model_that_declined_gives_way_to_another() {
        let events = events("refusal");
        let place = |event: &AgentEvent| events.iter().position(|it| it == event);
        let note = "Sonnet 5.5's safeguards stopped the response above · continuing once with \
                    that noted";
        let tried_again = place(&AgentEvent::Note(note.into())).unwrap();
        let changed = place(&AgentEvent::ModelChanged("claude-sonnet-5".into())).unwrap();
        assert!(tried_again < changed);
        let AgentEvent::Warning(why) = &events[changed - 1] else {
            panic!("{:?}", events[changed - 1]);
        };
        assert!(why.contains("Sonnet 5 is answering instead"), "{why}");
        assert!(!why.contains("Details"), "{why}");
    }

    #[test]
    fn a_turn_that_failed_without_a_result_says_its_errors() {
        let ended = |line: &str| {
            let mut translator = Translator::default();
            translator.on_line(line).pop().unwrap()
        };
        let gone = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"errors":["The folder is gone."]}"#;
        let failed = |why: &str| AgentEvent::TurnEnded(TurnOutcome::Failed(why.into()));
        assert_eq!(ended(gone), failed("The folder is gone."));
        let silent = r#"{"type":"result","subtype":"error_during_execution","is_error":true}"#;
        assert_eq!(ended(silent), failed("Claude stopped because of an error."));
    }
}
