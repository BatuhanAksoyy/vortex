//! What a paired phone asks for beyond the rows: the whole of one, the files
//! it names, every subagent; and what it lists the chat by.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod remote_pages {
    use gpui_kit::TestAppContext;
    use serde_json::json;
    use vortex_agent::{
        AgentEvent, BlockKey, SubagentChange, SubagentEvent, ToolCall, TurnOutcome,
    };
    use vortex_chat::{RowStatus, Standing};

    use super::common::Harness;

    fn call(id: &str, parent: Option<&str>, name: &str, input: serde_json::Value) -> AgentEvent {
        AgentEvent::ToolCall(ToolCall {
            id: id.into(),
            parent: parent.map(str::to_owned),
            name: name.into(),
            input,
        })
    }

    fn result(id: &str, output: String, is_error: bool) -> AgentEvent {
        AgentEvent::ToolResult {
            id: id.into(),
            output,
            pictures: Vec::new(),
            is_error,
            patch: Vec::new(),
        }
    }

    #[gpui_kit::test]
    fn a_long_output_shows_how_it_ended_and_comes_whole_when_asked(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "run the tests");
        let output: Vec<String> = (1..=400).map(|n| format!("ok {n}")).collect();
        let output = output.join("\n") + "\nExpected 3, got 4";
        harness.emit(
            cx,
            call("t", None, "Bash", json!({ "command": "npm test" })),
        );
        harness.emit(cx, result("t", output.clone(), true));
        let rows = harness.view.read_with(cx, |chat, _| chat.remote_rows());
        let row = rows.last().expect("the command's row");
        assert!(row.cut, "it says there is more");
        assert!(row.detail.ends_with("Expected 3, got 4"), "{}", row.detail);
        assert!(row.detail.contains(" lines left out …"), "{}", row.detail);
        let page = harness
            .view
            .read_with(cx, |chat, _| chat.remote_row_page(row.id));
        let (title, text) = page.expect("its page");
        assert_eq!(title, "Bash");
        assert_eq!(text, format!("npm test\n\nError:\n{output}"));
        assert!(
            harness
                .view
                .read_with(cx, |chat, _| chat.remote_row_page(9999))
                .is_none()
        );
    }

    #[gpui_kit::test]
    fn every_subagent_is_listed_under_the_one_that_started_it(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "look around");
        let started = |id: &str, name: &str| {
            AgentEvent::Subagent(SubagentEvent {
                call: id.into(),
                change: SubagentChange::Started {
                    description: name.into(),
                    kind: None,
                },
            })
        };
        let task = |name: &str| json!({ "description": name });
        harness.emit(cx, call("a", None, "Agent", task("Find the heron")));
        harness.emit(cx, started("a", "Find the heron"));
        harness.emit(cx, call("b", Some("a"), "Agent", task("Read the reeds")));
        harness.emit(cx, started("b", "Read the reeds"));
        let agents = harness.view.read_with(cx, |chat, _| chat.remote_agents());
        let told: Vec<_> = agents
            .iter()
            .map(|agent| (agent.depth, agent.name.as_str(), agent.status, agent.stops))
            .collect();
        let running = RowStatus::Pending;
        assert_eq!(
            told,
            [
                (0, "Find the heron", running, true),
                (1, "Read the reeds", running, true)
            ]
        );
        let inner = agents[1].id;
        let page = harness
            .view
            .read_with(cx, |chat, _| chat.remote_subagent_page(inner));
        assert_eq!(page.expect("its page").0, "Read the reeds");
        harness.commands();
        let stop = |cx: &mut TestAppContext, id| {
            harness
                .view
                .update(cx, |chat, cx| chat.remote_stop_agent(id, cx))
        };
        assert_eq!(stop(cx, inner), Ok(()));
        assert_eq!(
            harness.commands(),
            [vortex_agent::SessionCommand::StopSubagent("b".into())]
        );
        assert!(stop(cx, 9999).is_err());
    }

    #[gpui_kit::test]
    fn a_list_says_how_a_chat_stands_and_what_was_said_last(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let facts = |cx: &mut TestAppContext| {
            harness
                .view
                .read_with(cx, vortex_chat::ChatView::remote_facts)
        };
        assert_eq!((facts(cx).said, facts(cx).standing), (String::new(), None));
        harness.type_and_send(cx, "sync");
        let block = BlockKey {
            message_id: "m1".into(),
            index: 0,
        };
        let text = "**All 60** pass.\n".into();
        harness.emit(cx, AgentEvent::TextDelta { block, text });
        assert_eq!(facts(cx).said, "All 60 pass.");
        assert_eq!(harness.status(cx), vortex_chat::Status::Running);
        let failed = TurnOutcome::Failed("The server is overloaded".into());
        harness.emit(cx, AgentEvent::TurnEnded(failed));
        assert_eq!(facts(cx).standing, Some(Standing::Failed));
        harness.type_and_send(cx, "again");
        assert_eq!(facts(cx).standing, None, "it works again");
    }
}
