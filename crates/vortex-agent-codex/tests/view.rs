//! Captures of the model looking at a picture on disk and drawing some.

#[cfg(test)]
mod view {
    use serde_json::Value;
    use vortex_agent::AgentEvent;
    use vortex_agent_codex::{Start, Translator};

    fn events(captured: &str) -> Vec<AgentEvent> {
        let mut translator = Translator::new(Start::default());
        captured
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|record| record["dir"] == "out" && record["msg"].get("id").is_none())
            .flat_map(|record| translator.on_line(&record["msg"].to_string()).events)
            .collect()
    }

    /// The captured file is gone by now, so the result says so.
    #[test]
    fn a_picture_the_model_looks_at_shows_as_a_read() {
        let events = events(include_str!("fixtures/view.jsonl"));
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
    #[test]
    fn a_picture_the_model_draws_shows_with_its_file() {
        let events = events(include_str!("fixtures/drawing.jsonl"));
        let started = events.iter().filter(|event| {
            matches!(event, AgentEvent::ToolCall(call) if call.name == "Draw" && call.parent.is_none())
        });
        assert_eq!(started.count(), 2);
        let files: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::ToolInput { input, .. } => Some(input["file_path"].as_str()),
                _ => None,
            })
            .collect();
        assert!(files[0].is_some_and(|file| file.contains("/generated_images/")));
        assert_eq!(files[1], None);
        let results: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::ToolResult {
                    output,
                    pictures,
                    is_error,
                    ..
                } => Some((output.as_str(), pictures.as_slice(), *is_error)),
                _ => None,
            })
            .collect();
        let (drawn, failed) = (results[0], results[1]);
        assert_eq!((drawn.0, drawn.2), ("A red square on a white wall", false));
        assert_eq!(drawn.1[0].media_type, "image/png");
        assert_eq!(failed, ("The picture could not be drawn.", &[][..], true));
    }
}
