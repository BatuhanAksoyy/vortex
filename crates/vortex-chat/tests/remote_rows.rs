//! What a paired phone is shown of a chat: the pictures of its rows, its
//! subagents and the figures of the desktop's strip.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod remote_rows {
    use gpui_kit::TestAppContext;
    use serde_json::json;
    use vortex_agent::AgentEvent;

    use super::common::Harness;

    /// A picture a tool returned is listed in its row, and its bytes are what
    /// a phone gets when it asks, by the row and the place in it.
    #[gpui_kit::test]
    fn a_phone_is_told_of_a_pictures_row_and_can_ask_for_its_bytes(cx: &mut TestAppContext) {
        use vortex_agent::{Picture, ToolCall};

        let harness = Harness::new(cx);
        harness.type_and_send(cx, "read the picture");
        harness.emit(
            cx,
            AgentEvent::ToolCall(ToolCall {
                id: "read".into(),
                parent: None,
                name: "Read".into(),
                input: json!({ "file_path": "shot.png" }),
            }),
        );
        harness.emit(
            cx,
            AgentEvent::ToolResult {
                id: "read".into(),
                output: String::new(),
                pictures: vec![Picture {
                    media_type: "image/png".into(),
                    data: vec![1_u8, 2, 3].into(),
                }],
                is_error: false,
                patch: Vec::new(),
            },
        );
        let rows = harness.view.read_with(cx, |chat, _| chat.remote_rows());
        let tool = rows
            .iter()
            .find(|row| !row.pictures.is_empty())
            .expect("a row with a picture");
        assert_eq!(tool.pictures, [("image/png".to_owned(), 3)]);
        let id = tool.id;
        let ask = |cx: &mut TestAppContext, id: u64, index: usize| {
            harness
                .view
                .read_with(cx, |chat, _| chat.remote_picture(id, index))
        };
        let (media_type, data) = ask(cx, id, 0).expect("the picture");
        assert_eq!(
            (media_type.as_str(), &*data),
            ("image/png", &[1_u8, 2, 3][..])
        );
        assert!(ask(cx, id, 1).is_none(), "no second picture");
        assert!(ask(cx, id + 1000, 0).is_none(), "no such row");
    }

    fn meters(harness: &Harness, cx: &mut TestAppContext) -> Vec<vortex_chat::RemoteMeter> {
        cx.update(|cx| {
            let id = harness.view.entity_id();
            harness.view.read(cx).remote_meters(id, cx)
        })
    }

    fn subagent(change: vortex_agent::SubagentChange) -> AgentEvent {
        AgentEvent::Subagent(vortex_agent::SubagentEvent {
            call: "agent".into(),
            change,
        })
    }

    fn call(id: &str, parent: Option<&str>, name: &str, input: serde_json::Value) -> AgentEvent {
        AgentEvent::ToolCall(vortex_agent::ToolCall {
            id: id.into(),
            parent: parent.map(str::to_owned),
            name: name.into(),
            input,
        })
    }

    /// A subagent is one row: how it is doing first, then its steps and
    /// report, which a phone shows when it is opened.
    #[gpui_kit::test]
    fn a_subagent_reaches_the_phone_as_a_row_with_its_steps(cx: &mut TestAppContext) {
        use vortex_agent::{SubagentChange, SubagentEnd};
        use vortex_chat::{RowKind, RowStatus};

        let harness = Harness::new(cx);
        harness.type_and_send(cx, "look around");
        assert_eq!(harness.status(cx), vortex_chat::Status::Running);
        assert!(
            !harness.commands().is_empty(),
            "the message went to the agent"
        );
        let description = json!({ "description": "Find the heron" });
        let started = subagent(SubagentChange::Started {
            description: "Find the heron".into(),
            kind: Some("Explore".into()),
        });
        let read = json!({ "file_path": "pond.txt" });
        for event in [
            call("agent", None, "Agent", description),
            started,
            call("read", Some("agent"), "Read", read),
        ] {
            harness.emit(cx, event);
        }
        let row = |cx: &mut TestAppContext| {
            let rows = harness.view.read_with(cx, |chat, _| chat.remote_rows());
            rows.into_iter()
                .find(|row| row.kind == RowKind::Subagent)
                .expect("the subagent's row")
        };
        let running = row(cx);
        assert_eq!(running.text, "Agent: Find the heron");
        assert_eq!(running.status, Some(RowStatus::Pending));
        let detail = &running.detail;
        assert!(
            detail.contains("Explore") && detail.contains("• Read pond.txt"),
            "{detail}"
        );

        harness.emit(
            cx,
            subagent(SubagentChange::Finished {
                end: SubagentEnd::Completed,
                summary: "The heron is by the reeds.".into(),
                usage: None,
            }),
        );
        let done = row(cx);
        assert_eq!(done.status, Some(RowStatus::Ok));
        assert!(done.detail.starts_with("Done"), "{}", done.detail);
        assert!(
            done.detail
                .contains("Report:\nThe heron is by the reeds.\n\nSteps:"),
            "{}",
            done.detail
        );
        let agents = meters(&harness, cx);
        let agents = agents
            .iter()
            .find(|meter| meter.name == "Subagents")
            .expect("a subagents meter");
        assert_eq!(agents.value, "0 running of 1");
    }

    /// The figures of the desktop's strip, in its words: context, tokens and
    /// the cache.
    #[gpui_kit::test]
    fn a_phone_is_told_the_figures_the_desktop_shows(cx: &mut TestAppContext) {
        use vortex_agent::{ContextUsage, PromptTokens, SpentTokens};

        let harness = Harness::new(cx);
        assert_eq!(meters(&harness, cx), [], "nothing known yet");
        harness.emit(
            cx,
            AgentEvent::ContextUsage(ContextUsage {
                used_tokens: 50_000,
                max_tokens: 200_000,
                ..ContextUsage::default()
            }),
        );
        harness.emit(
            cx,
            AgentEvent::PromptTokens(PromptTokens {
                cached: 5_000,
                written: 1_000,
                uncached: 1,
                kept_for: None,
            }),
        );
        harness.emit(
            cx,
            AgentEvent::SpentTokens(SpentTokens {
                input: 2,
                cached: 5_000,
                written: 1_000,
                output: 300,
            }),
        );
        let meters = meters(&harness, cx);
        let find = |name: &str| {
            meters
                .iter()
                .find(|meter| meter.name == name)
                .unwrap_or_else(|| panic!("no {name} in {meters:?}"))
        };
        let context = find("Context window");
        assert_eq!(context.percent, Some(25));
        assert_eq!(context.value, "50k of 200k");
        assert_eq!(find("Tokens spent").value, "6.3k");
        let cache = find("Prompt cache");
        assert!(
            cache
                .notes
                .iter()
                .any(|note| note.starts_with("Last request: 5k read")),
            "{:?}",
            cache.notes
        );
    }
}
