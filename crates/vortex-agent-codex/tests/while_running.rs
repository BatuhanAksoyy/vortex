//! Replays messages sent while a turn runs: one steered into the turn, and
//! one the model hands to a subagent while it carries on.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod while_running {
    use vortex_agent::{AgentEvent, SessionCommand};
    use vortex_agent_codex::{Start, Translator};

    use super::common::{records, text, translate};

    mod refused;

    /// The translator, fed what app-server said until Vortex steered.
    fn before_steering(name: &str) -> Translator {
        let mut translator = Translator::new(Start::default());
        for (dir, msg) in records(name) {
            match dir.as_str() {
                "in" if msg["method"] == "turn/steer" => break,
                "in" => translator.on_sent(&msg.to_string()),
                "out" => drop(translator.on_line(&msg.to_string())),
                _ => {}
            }
        }
        translator
    }

    #[test]
    fn only_a_steered_message_joins_the_running_turn() {
        let mut translator = before_steering("steer");
        let sent = translator
            .on_command(SessionCommand::Send("next".into()))
            .out;
        assert_eq!(sent[0]["method"], "turn/start", "Send never steers");
        let mut translator = before_steering("steer");
        let out = translator
            .on_command(SessionCommand::Steer("extra too".into()))
            .out;
        let turn = records("steer")
            .into_iter()
            .find(|(dir, msg)| dir == "out" && msg["method"] == "turn/started")
            .unwrap()
            .1;
        assert_eq!(out[0]["method"], "turn/steer");
        assert_eq!(
            out[0]["params"]["expectedTurnId"],
            turn["params"]["turn"]["id"]
        );
        let events = translate("steer");
        assert_eq!(text(&events), "done\nextra");
        let ends = events
            .iter()
            .filter(|event| matches!(event, AgentEvent::TurnEnded(_)))
            .count();
        assert_eq!(ends, 1);
    }

    #[test]
    fn a_message_handed_to_a_subagent_runs_beside_the_turn() {
        let events = translate("aside");
        let started = events
            .iter()
            .any(|event| matches!(event, AgentEvent::Subagent(_)));
        assert!(started, "a subagent ran");
        let ends = events
            .iter()
            .filter(|event| matches!(event, AgentEvent::TurnEnded(_)))
            .count();
        assert_eq!(ends, 1, "the turn was not stopped");
        assert!(text(&events).ends_with("done"));
    }
}
