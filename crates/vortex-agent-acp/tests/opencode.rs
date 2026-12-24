//! What `OpenCode` tells when its model reads, changes, asks and hands on,
//! and when its server does not answer; recorded with a stand-in for the
//! model (`capture_stand_in.py`).

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod opencode {
    use serde_json::{Value, json};
    use vortex_agent::{
        AgentEvent, PermissionRequest, RetryCause, SubagentChange, SubagentEnd, ToolCall,
        TurnOutcome,
    };
    use vortex_agent_acp::Agent;

    use crate::common::{replay_as, reply};

    fn replay(fixture: &str) -> Vec<AgentEvent> {
        replay_as(Agent::OpenCode, fixture)
    }

    fn calls(events: &[AgentEvent]) -> Vec<&ToolCall> {
        let calls = events.iter().filter_map(|event| match event {
            AgentEvent::ToolCall(call) => Some(call),
            _ => None,
        });
        calls.collect()
    }

    fn requests(events: &[AgentEvent]) -> Vec<&PermissionRequest> {
        let requests = events.iter().filter_map(|event| match event {
            AgentEvent::PermissionRequest(request) => Some(request),
            _ => None,
        });
        requests.collect()
    }

    /// The output, the number of pictures, whether it failed and the changed
    /// lines of the result of call `id`.
    fn result<'a>(events: &'a [AgentEvent], id: &str) -> (&'a str, usize, bool, Vec<&'a str>) {
        let found = events.iter().find_map(|event| match event {
            AgentEvent::ToolResult {
                id: of,
                output,
                pictures,
                is_error,
                patch,
            } if of == id => {
                let lines = patch
                    .iter()
                    .flat_map(|hunk| &hunk.lines)
                    .map(String::as_str);
                Some((output.as_str(), pictures.len(), *is_error, lines.collect()))
            }
            _ => None,
        });
        found.unwrap()
    }

    #[test]
    fn tools_go_by_the_names_and_arguments_the_chat_knows() {
        let events = replay(include_str!("fixtures/tools.jsonl"));
        let names: Vec<_> = calls(&events)
            .iter()
            .map(|call| call.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "Read", "Edit", "Write", "Write", "Read", "Bash", "Grep", "Glob", "WebFetch"
            ]
        );
        let edit = &calls(&events)[1].input;
        assert_eq!(edit["file_path"], "/work/store.js");
        assert_eq!(edit["old_string"], "let a = 1;");
        assert_eq!(result(&events, "call_1").0, "1: let a = 1;\n2: let b = 2;");
        assert_eq!(
            result(&events, "call_2").3,
            ["-let a = 1;", "+let a = 2;", " let b = 2;"]
        );
        let (words, pictures, ..) = result(&events, "call_5");
        assert_eq!((words, pictures), ("", 1), "the picture the model saw");
        let (printed, _, failed, _) = result(&events, "call_6");
        assert_eq!(printed, "hi\nthere\n\nExit code: 3");
        assert!(failed);
        assert!(result(&events, "call_9").2, "the page that cannot be read");
    }

    #[test]
    fn a_card_shows_what_an_edit_changes() {
        let events = replay(include_str!("fixtures/tools.jsonl"));
        let asked = requests(&events);
        assert_eq!(asked.len(), 3);
        assert_eq!(asked[0].tool, "Edit");
        let patch = asked[0].input["patch"].as_str().unwrap();
        assert!(patch.contains("-let a = 1;\n+let a = 2;"), "{patch}");
        assert_eq!(asked[1].tool, "Write");
        assert_eq!(asked[1].input["new_file"], true);
        assert_eq!(asked[2].tool, "Edit", "a file that is written over");
        assert!(asked.iter().all(|request| request.description.is_none()));
    }

    #[test]
    fn a_patch_is_a_row_for_each_file_and_one_card() {
        let events = replay(include_str!("fixtures/patch.jsonl"));
        let rows = calls(&events);
        let names: Vec<_> = rows.iter().map(|call| call.name.as_str()).collect();
        assert_eq!(names, ["Edit", "Write", "Delete", "Edit"]);
        assert_eq!(rows[2].input["file_path"], "/work/old.md");
        assert_eq!(rows[3].input["moved_to"], "d.js");
        assert_eq!(result(&events, "call_1#3").3, ["-x", "+y"]);
        let [asked] = requests(&events)[..] else {
            panic!("one card");
        };
        let changes = asked.input["changes"].as_array().unwrap();
        let tools: Vec<_> = changes.iter().map(|change| &change["tool"]).collect();
        assert_eq!(tools, ["Edit", "Write", "Delete", "Edit"]);
        assert_eq!(changes[2]["content"], "gone\n");
    }

    #[test]
    fn a_folder_outside_the_project_is_asked_for_by_name() {
        let events = replay(include_str!("fixtures/folder.jsonl"));
        let asked = requests(&events);
        assert!(asked.iter().all(|request| request.tool == "RequestAccess"));
        assert_eq!(asked[0].input, json!({ "write": ["/shared"] }));
        assert_eq!(asked[1].input, json!({ "read": ["/shared"] }));
    }

    #[test]
    fn questions_come_on_a_card_and_their_answers_go_back() {
        // The replay checks the answer against the recording.
        let events = replay(include_str!("fixtures/question.jsonl"));
        let [asked] = requests(&events)[..] else {
            panic!("one card");
        };
        assert_eq!(asked.questions.len(), 2);
        assert_eq!(asked.questions[0].options[0].label, "SQLite");
        assert!(asked.questions[1].multi_select);
        assert_eq!(calls(&events)[0].name, "AskUserQuestion");
        assert!(
            result(&events, "call_1")
                .0
                .contains("\"Which database?\"=\"DuckDB\"")
        );
        let dismissed = replay(include_str!("fixtures/dismissed.jsonl"));
        assert!(result(&dismissed, "call_1").2);
        assert!(dismissed.contains(&AgentEvent::TurnEnded(TurnOutcome::Interrupted)));
    }

    #[test]
    fn a_subagent_is_a_card_with_its_steps_and_goes_on_after_the_turn() {
        let events = replay(include_str!("fixtures/subagent.jsonl"));
        let children = calls(&events);
        let named = |name: &str| {
            let call = children
                .iter()
                .find(|call| call.input["description"] == name);
            *call.unwrap()
        };
        let (first, nested) = (named("Count the files"), named("Read one"));
        assert_eq!(first.name, "Agent");
        assert_eq!(nested.parent.as_deref(), Some(first.id.as_str()));
        let command = children.iter().find(|call| call.name == "Bash").unwrap();
        assert_eq!(command.parent.as_deref(), Some(first.id.as_str()));
        let asked = requests(&events)[0];
        assert_eq!(asked.subagent.as_deref(), Some(first.id.as_str()));
        let ended = |call: &str| {
            let ends = events.iter().filter_map(|event| match event {
                AgentEvent::Subagent(it) if it.call == call => match &it.change {
                    SubagentChange::Finished { end, summary, .. } => Some((*end, summary.as_str())),
                    _ => None,
                },
                _ => None,
            });
            ends.collect::<Vec<_>>()
        };
        assert_eq!(ended(&first.id)[0], (SubagentEnd::Completed, "Two files."));
        assert_eq!(
            ended(&nested.id),
            [(SubagentEnd::Completed, "It is empty.")]
        );
        let failed = named("Fail");
        assert_eq!(ended(&failed.id), [(SubagentEnd::Failed, "Bad request")]);
        let told = |words: &str| {
            events.iter().any(
                |event| matches!(event, AgentEvent::ToolResult { output, .. } if output.contains(words)),
            )
        };
        assert!(!told("working in the background"), "that is for the model");
    }

    #[test]
    fn a_server_in_trouble_is_told_as_what_it_is() {
        let events = replay(include_str!("fixtures/trouble.jsonl"));
        let retry = events.iter().find_map(|event| match event {
            AgentEvent::Retrying(retry) => Some(*retry),
            _ => None,
        });
        let retry = retry.unwrap();
        assert_eq!((retry.cause, retry.attempt), (RetryCause::Busy, 1));
        assert!(retry.at.is_some());
        let limit = events.iter().find_map(|event| match event {
            AgentEvent::Usage(usage) => usage.limited,
            _ => None,
        });
        assert!(limit.unwrap().until.is_some());
        let failures: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::TurnEnded(TurnOutcome::Failed(why)) => Some(why.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            failures,
            [
                "You exceeded your current quota.",
                "Authentication required: provider authentication required",
                "The answer was cut off at the model's length limit."
            ]
        );
    }

    #[test]
    fn a_compaction_is_told_as_it_begins_and_ends() {
        let events = replay(include_str!("fixtures/compact.jsonl"));
        let told: Vec<_> = events
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    AgentEvent::Compacting(_)
                        | AgentEvent::Compacted(_)
                        | AgentEvent::CompactFailed
                )
            })
            .collect();
        assert!(matches!(
            told[..],
            [
                AgentEvent::Compacting(true),
                AgentEvent::Compacting(false),
                AgentEvent::Compacted(done),
                AgentEvent::Compacting(true),
                AgentEvent::Compacting(false),
                AgentEvent::CompactFailed,
            ] if done.before == 1230 && !done.automatic
        ));
        assert!(events.contains(&AgentEvent::Note("Nothing to compact yet.".into())));
    }

    #[test]
    fn a_script_that_calls_one_tool_is_drawn_as_the_tool() {
        let events = replay(include_str!("fixtures/scripts.jsonl"));
        let names: Vec<_> = calls(&events)
            .iter()
            .map(|call| call.name.as_str())
            .collect();
        assert_eq!(names, ["mcp__vortex__page_title", "Script"]);
        assert_eq!(calls(&events)[1].input, json!({ "code": "return 1 + 1;" }));
        assert_eq!(reply(&events), "done");
        assert_eq!(result(&events, "call_1").0, "The page is titled Vortex.");
    }

    #[test]
    fn the_recordings_are_of_opencode() {
        let first = include_str!("fixtures/tools.jsonl").lines().nth(1).unwrap();
        let answer: Value = serde_json::from_str(first).unwrap();
        assert_eq!(answer["msg"]["result"]["agentInfo"]["name"], "OpenCode");
    }
}
