//! A capture of the model looking at a picture on disk.

#[cfg(test)]
mod view {
    use serde_json::Value;
    use vortex_agent::AgentEvent;
    use vortex_agent_codex::{Start, Translator};

    /// The captured file is gone by now, so the result says so.
    #[test]
    fn a_picture_the_model_looks_at_shows_as_a_read() {
        let mut translator = Translator::new(Start::default());
        let events: Vec<AgentEvent> = include_str!("fixtures/view.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|record| record["dir"] == "out" && record["msg"].get("id").is_none())
            .flat_map(|record| translator.on_line(&record["msg"].to_string()).events)
            .collect();
        assert!(
            events
                .iter()
                .any(|event| matches!(event, AgentEvent::ToolCall(call)
            if call.name == "Read" && call.input["file_path"] == "/work/square.png"))
        );
        assert!(events.iter().any(
            |event| matches!(event, AgentEvent::ToolResult { output, .. }
            if output == "The picture could not be read.")
        ));
    }
}
