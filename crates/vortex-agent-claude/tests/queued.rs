//! Replays messages sent while a turn runs: one the CLI hands to the model
//! with the next tool result, and one the model hands to a subagent in the
//! background while it carries on.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod queued {
    use vortex_agent::{AgentEvent, SessionCommand, TurnOutcome};
    use vortex_agent_claude::Translator;

    use super::common::output_lines;

    fn translate(name: &str) -> Vec<AgentEvent> {
        let mut translator = Translator::default();
        output_lines(name)
            .iter()
            .flat_map(|line| translator.on_line(line))
            .collect()
    }

    fn turn_ends(events: &[AgentEvent]) -> usize {
        events
            .iter()
            .filter(|event| matches!(event, AgentEvent::TurnEnded(_)))
            .count()
    }

    fn text(events: &[AgentEvent]) -> String {
        events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::TextDelta { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_message_sent_while_a_turn_runs_joins_it() {
        // Steered, the message goes out as any other: the CLI queues it.
        let sent = Translator::default()
            .on_command(SessionCommand::Steer("extra too".into()))
            .unwrap();
        let next = Translator::default()
            .on_command(SessionCommand::Send("extra too".into()))
            .unwrap();
        assert_eq!(sent["type"], "user");
        assert_eq!(sent, next);
        let events = translate("queued");
        assert_eq!(turn_ends(&events), 1, "one turn answers both");
        assert!(text(&events).ends_with("done\nextra"));
    }

    #[test]
    fn a_message_handed_to_a_subagent_does_not_stop_the_turn() {
        let events = translate("aside");
        let subagent = events
            .iter()
            .any(|event| matches!(event, AgentEvent::Subagent(_)));
        assert!(subagent, "a subagent ran");
        let outcomes: Vec<&TurnOutcome> = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::TurnEnded(outcome) => Some(outcome),
                _ => None,
            })
            .collect();
        // The turn, then the one its report starts.
        assert_eq!(outcomes, [&TurnOutcome::Completed, &TurnOutcome::Completed]);
        assert!(text(&events).contains("lantern"));
    }
}
