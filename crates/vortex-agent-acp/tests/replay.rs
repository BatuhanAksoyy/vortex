// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod replay {
    use serde_json::Value;
    use vortex_agent::{AgentEvent, Effort, PermissionMode, Remember, SessionCommand, TurnOutcome};
    use vortex_agent_acp::{Agent, Start, Step, Translator};

    use crate::common::{replay_as, reply};

    fn replay(fixture: &str) -> Vec<AgentEvent> {
        replay_as(Agent::OpenCode, fixture)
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

    #[test]
    fn a_session_with_opencode_1_ends_with_what_is_needed() {
        let mut translator = Translator::new(Start::default());
        let begin = translator.begin();
        let initialized = serde_json::json!({
            "jsonrpc": "2.0", "id": begin["id"], "result": { "agentInfo": { "version": "1.19.6" } }
        });
        let step = translator.on_line(&initialized.to_string());
        assert_eq!(step.out, Vec::<Value>::new());
        assert!(step.exit.is_some_and(|why| why.contains("OpenCode 2")));
    }

    /// What starting a session answers once `commands` were given before it.
    fn started_after(start: Start, commands: Vec<SessionCommand>) -> Step {
        let mut translator = Translator::new(start);
        let begin = translator.begin();
        for command in commands {
            assert_eq!(translator.on_command(command).out, Vec::<Value>::new());
        }
        let initialized = serde_json::json!({
            "jsonrpc": "2.0", "id": begin["id"], "result": { "agentInfo": { "version": "2" } }
        });
        let new_session = translator.on_line(&initialized.to_string());
        let created = serde_json::json!({
            "jsonrpc": "2.0", "id": new_session.out[0]["id"],
            "result": { "sessionId": "ses", "configOptions": [{
                "id": "mode", "currentValue": "build",
                "options": [{"value": "build"}, {"value": "plan"}]
            }] }
        });
        translator.on_line(&created.to_string())
    }

    #[test]
    fn a_mode_picked_while_starting_is_applied_when_ready() {
        let pick = SessionCommand::SetMode(PermissionMode::Plan);
        let ready = started_after(Start::default(), vec![pick]);
        assert_eq!(ready.out[0]["params"]["configId"], "mode");
        assert_eq!(ready.out[0]["params"]["value"], "plan");
    }

    /// `OpenCode` calls it `build`, as it does asking before edits.
    #[test]
    fn a_session_started_bypassing_permissions_says_so() {
        let start = Start {
            mode: PermissionMode::BypassPermissions,
            ..Start::default()
        };
        let ready = started_after(start, Vec::new());
        assert!(ready.events.iter().any(|event| matches!(
            event,
            AgentEvent::Ready(info) if info.mode == PermissionMode::BypassPermissions
        )));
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
            + include_str!("fixtures/mcp_permission.jsonl")
            + include_str!("fixtures/tools.jsonl")
            + include_str!("fixtures/patch.jsonl")
            + include_str!("fixtures/folder.jsonl")
            + include_str!("fixtures/question.jsonl")
            + include_str!("fixtures/dismissed.jsonl")
            + include_str!("fixtures/subagent.jsonl")
            + include_str!("fixtures/trouble.jsonl")
            + include_str!("fixtures/compact.jsonl")
            + include_str!("fixtures/reopened.jsonl")
            + include_str!("fixtures/scripts.jsonl")
            + include_str!("fixtures/antigravity/controls.jsonl")
            + include_str!("fixtures/antigravity/turn.jsonl")
            + include_str!("fixtures/antigravity/effort.jsonl")
            + include_str!("fixtures/antigravity/allow.jsonl")
            + include_str!("fixtures/antigravity/deny.jsonl")
            + include_str!("fixtures/antigravity/cancel.jsonl")
            + include_str!("fixtures/antigravity/resume.jsonl")
            + include_str!("fixtures/antigravity/history.jsonl")
            + include_str!("fixtures/antigravity/mcp.jsonl")
            + include_str!("fixtures/antigravity/mcp_permission.jsonl")
            + include_str!("fixtures/antigravity/command.jsonl")
            + include_str!("fixtures/antigravity/usage.json");
        for private in [
            "/Users/",
            "/home/",
            "/root/",
            "vx-capture.",
            "vortex_bridge_token",
        ] {
            assert!(!fixtures.contains(private), "fixture contains {private}");
        }
    }
}
