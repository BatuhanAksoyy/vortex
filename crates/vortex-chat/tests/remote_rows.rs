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

    use vortex_chat::RowKind;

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
        assert_finished_subagent_told(&harness, cx);
    }

    /// The page of a subagent holds all it did, not the last few steps of
    /// its row.
    #[gpui_kit::test]
    fn a_subagents_page_holds_every_step_and_what_it_said(cx: &mut TestAppContext) {
        use vortex_agent::{SubagentChange, SubagentEnd};

        let harness = Harness::new(cx);
        harness.type_and_send(cx, "look around");
        let read = json!({ "file_path": "pond.txt" });
        for event in [
            call(
                "agent",
                None,
                "Agent",
                json!({ "description": "Find the heron", "prompt": "Look by the reeds" }),
            ),
            subagent(SubagentChange::Started {
                description: "Find the heron".into(),
                kind: None,
            }),
            call("read", Some("agent"), "Read", read),
            subagent(SubagentChange::Finished {
                end: SubagentEnd::Completed,
                summary: "By the reeds.".into(),
                usage: None,
            }),
        ] {
            harness.emit(cx, event);
        }
        let id = harness.view.read_with(cx, |chat, _| {
            chat.remote_rows()
                .iter()
                .find(|row| row.kind == RowKind::Subagent)
                .map(|row| row.id)
        });
        let (title, text) = harness
            .view
            .read_with(cx, |chat, _| {
                chat.remote_subagent_page(id.expect("its row"))
            })
            .expect("its page");
        assert_eq!(title, "Find the heron");
        assert!(text.contains("Asked:\nLook by the reeds"), "{text}");
        assert!(
            text.contains("1. Read") && text.contains("Report:\nBy the reeds."),
            "{text}"
        );
    }

    /// The subagents meter says none runs, and notes the one that finished.
    fn assert_finished_subagent_told(harness: &Harness, cx: &mut TestAppContext) {
        let agents = meters(harness, cx);
        let agents = agents
            .iter()
            .find(|meter| meter.name == "Subagents")
            .expect("a subagents meter");
        assert_eq!(agents.value, "0 running of 1");
        assert_eq!(agents.notes.len(), 1);
        assert!(
            agents.notes[0].starts_with("Find the heron — Done"),
            "{:?}",
            agents.notes
        );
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

    fn thought(text: &str) -> AgentEvent {
        AgentEvent::ThinkingDelta {
            block: vortex_agent::BlockKey {
                message_id: "m-1".into(),
                index: 0,
            },
            text: text.into(),
        }
    }

    /// A thought is a row of its own with the desktop's line for it, which
    /// counts tokens as they come and says how long it took once it is done,
    /// and its summary to open.
    #[gpui_kit::test]
    fn a_thought_is_a_row_with_the_desktops_line_and_its_summary(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "why does it fail");
        harness.emit(cx, thought("\nChecking the watcher first.\n"));
        harness.emit(cx, AgentEvent::ThinkingTokens(214));
        let rows =
            |cx: &mut TestAppContext| harness.view.read_with(cx, |chat, _| chat.remote_rows());
        let kinds = |rows: &[vortex_chat::Row]| rows.iter().map(|row| row.kind).collect::<Vec<_>>();
        let live = rows(cx);
        assert_eq!(
            kinds(&live),
            [RowKind::User, RowKind::Thought],
            "after the user's own message, in order"
        );
        assert_eq!(live[1].text, "Thinking · ~214 tokens");
        assert_eq!(live[1].detail, "Checking the watcher first.", "trimmed");
        assert_eq!(live[1].status, None, "it has no outcome of its own");
        harness.emit(
            cx,
            AgentEvent::ThinkingTime {
                message_id: "m-1".into(),
                duration: std::time::Duration::from_millis(4200),
            },
        );
        assert_eq!(rows(cx)[1].text, "Thought for 4.2s · ~214 tokens");
    }

    /// A terminal's row opens, on the phone, to the whole command and not only
    /// its first line, which is all the row's header has room for.
    #[gpui_kit::test]
    fn a_command_reaches_the_phone_in_every_line(cx: &mut TestAppContext) {
        use vortex_agent::ToolCall;
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "run it");
        let command = "cd /work\ncargo test\n  --quiet";
        let call = ToolCall {
            id: "tool-1".into(),
            parent: None,
            name: "Bash".into(),
            input: json!({ "command": command }),
        };
        harness.emit(cx, AgentEvent::ToolCall(call));
        let rows = harness.view.read_with(cx, |chat, _| chat.remote_rows());
        assert_eq!(rows[1].detail, command, "whole, as typed");
        let long = "x".repeat(5_000);
        let call = ToolCall {
            id: "tool-2".into(),
            parent: None,
            name: "Bash".into(),
            input: json!({ "command": long }),
        };
        harness.emit(cx, AgentEvent::ToolCall(call));
        let rows = harness.view.read_with(cx, |chat, _| chat.remote_rows());
        assert!(rows[2].detail.chars().count() < 1_300, "a long one is cut");
        assert!(rows[2].detail.ends_with('…'), "and says so");
    }

    /// The working row's words are the desktop's, for this turn, and nothing
    /// is said while nothing runs.
    #[gpui_kit::test]
    fn the_phone_is_told_what_the_working_row_says_while_a_turn_runs(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let working = |cx: &mut TestAppContext| {
            cx.update(|cx| harness.view.read(cx).remote_controls(cx).working)
        };
        let started = |cx: &mut TestAppContext| {
            cx.update(|cx| harness.view.read(cx).remote_controls(cx).started_at)
        };
        assert_eq!(working(cx), "", "nothing runs");
        assert_eq!(started(cx), 0, "no turn, no time it began");
        harness.type_and_send(cx, "one");
        let began = started(cx);
        assert!(
            began > 1_700_000_000_000,
            "the turn's start, in ms: {began}"
        );
        let verb = working(cx);
        assert!(
            !verb.is_empty() && !verb.contains('…'),
            "a verb, its ellipsis the phone's own: {verb:?}"
        );
        harness.emit(cx, AgentEvent::Compacting(true));
        assert_eq!(working(cx), "Compacting the conversation");
        harness.emit(cx, AgentEvent::Compacting(false));
        assert_eq!(working(cx), verb, "back to the turn's own");
        assert_eq!(started(cx), began, "compacting does not restart the clock");
        harness.emit(
            cx,
            AgentEvent::TurnEnded(vortex_agent::TurnOutcome::Completed),
        );
        assert_eq!(working(cx), "", "done");
        assert_eq!(started(cx), 0, "done, no clock");
    }
}
