#[cfg(test)]
mod replay {
    use std::collections::VecDeque;

    use serde_json::Value;
    use vortex_agent::{
        AgentEvent, Decision, Effort, Message, PermissionMode, Remember, RuleScope, SessionCommand,
        ToolServer, TurnOutcome,
    };
    use vortex_agent_acp::{Start, Step, Translator};

    fn replay(fixture: &str) -> Vec<AgentEvent> {
        let records: Vec<Value> = fixture
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let mut translator = Translator::new(start(&records));
        let mut out = VecDeque::from([translator.begin()]);
        let mut events = Vec::new();
        for record in records {
            let msg = &record["msg"];
            match record["dir"].as_str().unwrap() {
                "in" => check_sent(msg, &mut translator, &mut events, &mut out),
                "out" => collect(translator.on_line(&msg.to_string()), &mut events, &mut out),
                "note" => {}
                dir => panic!("unknown direction {dir}"),
            }
        }
        assert!(out.is_empty());
        events
    }

    fn check_sent(
        msg: &Value,
        translator: &mut Translator,
        events: &mut Vec<AgentEvent>,
        out: &mut VecDeque<Value>,
    ) {
        if out.is_empty() {
            collect(translator.on_command(command(msg)), events, out);
        }
        let mut sent = out.pop_front().unwrap();
        if msg["method"] == "initialize" {
            sent["params"]["clientInfo"]["version"] =
                msg["params"]["clientInfo"]["version"].clone();
        }
        assert_eq!(&sent, msg);
    }

    fn start(records: &[Value]) -> Start {
        let resume = records
            .iter()
            .find_map(|record| record["msg"]["first_session"].as_str());
        let mcp = records
            .iter()
            .find_map(|record| record["msg"]["params"]["mcpServers"].as_array()?.first());
        let tools = mcp.map(|server| ToolServer {
            name: server["name"].as_str().unwrap().into(),
            command: server["command"].as_str().unwrap().into(),
            args: server["args"]
                .as_array()
                .unwrap()
                .iter()
                .map(|arg| arg.as_str().unwrap().to_owned())
                .collect(),
            env: Vec::new(),
            commits: false,
            commit_directives: Vec::new(),
            tools: Vec::new(),
            asking: Vec::new(),
        });
        Start {
            cwd: "/work".into(),
            resume: resume.map(str::to_owned),
            tools,
            ..Start::default()
        }
    }

    fn collect(step: Step, events: &mut Vec<AgentEvent>, out: &mut VecDeque<Value>) {
        assert_eq!(step.exit, None);
        events.extend(step.events);
        out.extend(step.out);
    }

    fn command(message: &Value) -> SessionCommand {
        let params = &message["params"];
        match message["method"].as_str() {
            Some("session/set_config_option") => config_command(params),
            Some("session/prompt" | "_session/steering") => prompt_command(message),
            Some("session/cancel") => SessionCommand::Interrupt,
            None => SessionCommand::Permission {
                request_id: message["id"].to_string(),
                decision: match message["result"]["outcome"]["optionId"].as_str() {
                    Some("once") => Decision::Allow,
                    Some("always") => Decision::AllowAlways(RuleScope::Project),
                    _ => Decision::Deny { feedback: None },
                },
            },
            method => panic!("unexpected client message: {method:?}"),
        }
    }

    fn config_command(params: &Value) -> SessionCommand {
        match params["configId"].as_str() {
            Some("model") => SessionCommand::SetModel(params["value"].as_str().unwrap().into()),
            Some("effort") => {
                SessionCommand::SetEffort(serde_json::from_value(params["value"].clone()).unwrap())
            }
            Some("mode") => SessionCommand::SetMode(PermissionMode::Plan),
            other => panic!("unexpected configuration option: {other:?}"),
        }
    }

    fn prompt_command(message: &Value) -> SessionCommand {
        let text = message["params"]["prompt"][0]["text"].as_str().unwrap();
        let prompt = Message {
            text: text.into(),
            ..Message::default()
        };
        if message["method"] == "_session/steering" {
            SessionCommand::Steer(prompt)
        } else {
            SessionCommand::Send(prompt)
        }
    }

    fn reply(events: &[AgentEvent]) -> String {
        events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::TextDelta { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn controls_and_text_turn() {
        let controls = replay(include_str!("fixtures/controls.jsonl"));
        assert!(
            controls
                .iter()
                .any(|event| matches!(event, AgentEvent::Ready(info) if info.models.len() == 3))
        );
        assert!(controls.contains(&AgentEvent::ModelChanged("opencode/big-pickle".into())));
        assert!(controls.contains(&AgentEvent::ModeChanged(PermissionMode::Plan)));
        let turn = replay(include_str!("fixtures/turn.jsonl"));
        assert_eq!(reply(&turn).trim(), "hello");
        assert!(turn.iter().any(
            |event| matches!(event, AgentEvent::ContextUsage(usage) if usage.max_tokens == 200_000)
        ));
        assert!(turn.contains(&AgentEvent::TurnEnded(TurnOutcome::Completed)));
    }

    #[test]
    fn selecting_a_model_replaces_its_effort_options() {
        let events = replay(include_str!("fixtures/effort.jsonl"));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, AgentEvent::ModelsChanged(models) if
            models.iter().any(|model| model.id == "opencode/deepseek-v4.1-flash-free"
                && model.efforts == [Effort::Low, Effort::High, Effort::Max])))
        );
        assert!(events.contains(&AgentEvent::EffortChanged(Some(Effort::Low))));
    }

    #[test]
    fn approvals_use_the_agents_options() {
        for (capture, denied) in [
            (include_str!("fixtures/allow.jsonl"), false),
            (include_str!("fixtures/deny.jsonl"), true),
        ] {
            let events = replay(capture);
            assert!(events.iter().any(|event| matches!(event, AgentEvent::PermissionRequest(request) if request.tool == "Bash" && request.input["command"] == "echo vortex")));
            assert!(events.iter().any(|event| matches!(event, AgentEvent::ToolCall(call) if call.name == "Bash" && call.input["command"] == "echo vortex")));
            assert!(events.iter().any(|event| matches!(event, AgentEvent::ToolResult { is_error, output, .. } if *is_error == denied && !output.is_empty())));
        }
    }

    /// What a permission request makes the translator do in `mode`.
    fn requested(mode: PermissionMode) -> Step {
        let mut translator = Translator::new(Start {
            mode,
            ..Start::default()
        });
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 0, "method": "session/request_permission",
            "params": {
                "sessionId": "ses", "toolCall": { "toolCallId": "t", "title": "x", "kind": "execute",
                    "rawInput": {} },
                "options": [
                    {"optionId": "once", "kind": "allow_once", "name": "Allow once"},
                    {"optionId": "reject", "kind": "reject_once", "name": "Reject"}
                ]
            }
        });
        translator.on_line(&request.to_string())
    }

    /// A model picked before the agent has a session is asked for once it has
    /// one, not lost with the old model staying.
    #[test]
    fn a_model_picked_while_starting_is_applied_when_ready() {
        let mut translator = Translator::new(Start::default());
        let begin = translator.begin();
        assert_eq!(begin["method"], "initialize");
        let picked = translator.on_command(SessionCommand::SetModel("opencode/other".into()));
        assert_eq!(picked.out, Vec::<Value>::new());
        let initialized = serde_json::json!({
            "jsonrpc": "2.0", "id": begin["id"], "result": { "agentInfo": { "version": "2" } }
        });
        let new_session = translator.on_line(&initialized.to_string());
        let created = serde_json::json!({
            "jsonrpc": "2.0", "id": new_session.out[0]["id"],
            "result": { "sessionId": "ses", "configOptions": [{
                "id": "model", "currentValue": "opencode/first",
                "options": [{"value": "opencode/first"}, {"value": "opencode/other"}]
            }] }
        });
        let ready = translator.on_line(&created.to_string());
        assert_eq!(ready.out[0]["method"], "session/set_config_option");
        assert_eq!(ready.out[0]["params"]["value"], "opencode/other");
    }

    /// Only Bypass, the desktop app's auto-accept, answers for the user.
    #[test]
    fn bypass_answers_what_the_agent_asks_and_other_modes_ask_the_user() {
        for mode in [PermissionMode::AskBeforeEdits, PermissionMode::Plan] {
            let step = requested(mode);
            assert!(matches!(
                step.events.as_slice(),
                [AgentEvent::PermissionRequest(_)]
            ));
        }
        let step = requested(PermissionMode::BypassPermissions);
        assert_eq!(step.events, []);
        assert_eq!(step.out[0]["result"]["outcome"]["optionId"], "once");
    }

    #[test]
    fn always_allow_is_offered_for_the_project() {
        let events = replay(include_str!("fixtures/always.jsonl"));
        assert!(events.iter().any(
            |event| matches!(event, AgentEvent::PermissionRequest(request)
            if request.remember == Some(Remember::ProjectRule))
        ));
    }

    #[test]
    fn cancel_and_steer() {
        let cancel = replay(include_str!("fixtures/cancel.jsonl"));
        assert!(cancel.contains(&AgentEvent::TurnEnded(TurnOutcome::Interrupted)));
        let steer = replay(include_str!("fixtures/steer.jsonl"));
        assert_eq!(
            steer
                .iter()
                .filter(|event| matches!(event, AgentEvent::TurnEnded(_)))
                .count(),
            1
        );
        assert!(reply(&steer).contains("extra"));
    }

    #[test]
    fn resume_and_mcp() {
        let resume = replay(include_str!("fixtures/resume.jsonl"));
        assert_eq!(reply(&resume).trim(), "marigold");
        let mcp = replay(include_str!("fixtures/mcp.jsonl"));
        assert!(mcp.iter().any(|event| matches!(event, AgentEvent::ToolResult { output, .. } if output.contains("The page is titled Vortex."))));
    }

    #[test]
    fn mcp_can_request_permission_inside_code_mode() {
        let events = replay(include_str!("fixtures/mcp_permission.jsonl"));
        assert!(events.iter().any(|event| matches!(event, AgentEvent::PermissionRequest(request)
            if request.input["code"].as_str().is_some_and(|code| code.contains("tools.vortex.page_title")))));
        assert!(events.iter().any(
            |event| matches!(event, AgentEvent::ToolResult { output, .. }
            if output.contains("The page is titled Vortex."))
        ));
    }

    #[test]
    fn fixtures_hold_no_personal_data() {
        let fixtures = include_str!("fixtures/controls.jsonl").to_owned()
            + include_str!("fixtures/turn.jsonl")
            + include_str!("fixtures/effort.jsonl")
            + include_str!("fixtures/allow.jsonl")
            + include_str!("fixtures/always.jsonl")
            + include_str!("fixtures/deny.jsonl")
            + include_str!("fixtures/cancel.jsonl")
            + include_str!("fixtures/steer.jsonl")
            + include_str!("fixtures/resume.jsonl")
            + include_str!("fixtures/history.jsonl")
            + include_str!("fixtures/mcp.jsonl")
            + include_str!("fixtures/mcp_permission.jsonl");
        for private in ["/Users/", "/home/", "vx-capture.", "vortex_bridge_token"] {
            assert!(!fixtures.contains(private), "fixture contains {private}");
        }
    }
}
