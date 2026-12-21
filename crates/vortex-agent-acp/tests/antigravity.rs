// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod antigravity {
    use vortex_agent::{AgentEvent, Effort, PermissionMode, TurnOutcome};
    use vortex_agent_acp::Agent;

    use crate::common::{replay_as, reply};

    fn antigravity(name: &str) -> Vec<AgentEvent> {
        let fixture = match name {
            "controls" => include_str!("fixtures/antigravity/controls.jsonl"),
            "turn" => include_str!("fixtures/antigravity/turn.jsonl"),
            "effort" => include_str!("fixtures/antigravity/effort.jsonl"),
            "allow" => include_str!("fixtures/antigravity/allow.jsonl"),
            "deny" => include_str!("fixtures/antigravity/deny.jsonl"),
            "cancel" => include_str!("fixtures/antigravity/cancel.jsonl"),
            "resume" => include_str!("fixtures/antigravity/resume.jsonl"),
            "mcp" => include_str!("fixtures/antigravity/mcp.jsonl"),
            "mcp_permission" => include_str!("fixtures/antigravity/mcp_permission.jsonl"),
            _ => include_str!("fixtures/antigravity/command.jsonl"),
        };
        replay_as(Agent::Antigravity, fixture)
    }

    #[test]
    fn antigravity_controls_and_text_turn() {
        let controls = antigravity("controls");
        assert!(controls.contains(&AgentEvent::ModelChanged("gemini-4-hydrogen".into())));
        assert!(controls.contains(&AgentEvent::ModeChanged(PermissionMode::Plan)));
        let turn = antigravity("turn");
        assert_eq!(reply(&turn).trim(), "hello");
        assert!(turn.iter().any(|event| matches!(event, AgentEvent::ContextUsage(usage) if usage.max_tokens == 1_048_576)));
        assert!(turn.contains(&AgentEvent::TurnEnded(TurnOutcome::Completed)));
    }

    #[test]
    fn antigravity_effort_follows_the_models_thinking_levels() {
        let started = antigravity("turn");
        assert!(
            started
                .iter()
                .any(|event| matches!(event, AgentEvent::Ready(info) if
            info.models.iter().any(|model| model.id == "gemini-4-neon"
                && model.efforts == [Effort::Low, Effort::Medium, Effort::High])))
        );
        let events = antigravity("effort");
        assert!(events.contains(&AgentEvent::EffortChanged(Some(Effort::Low))));
    }

    #[test]
    fn antigravity_approvals_pick_the_agents_options() {
        for (name, denied) in [("allow", false), ("deny", true)] {
            let events = antigravity(name);
            assert!(events.iter().any(|event| matches!(event, AgentEvent::PermissionRequest(request) if request.tool == "Bash" && request.input["command"] == "echo vortex")), "{name}");
            assert!(events.iter().any(|event| matches!(event, AgentEvent::ToolResult { is_error, .. } if *is_error == denied)), "{name}");
        }
    }

    #[test]
    fn antigravity_cancel_resume_and_slash_commands() {
        assert!(antigravity("cancel").contains(&AgentEvent::TurnEnded(TurnOutcome::Interrupted)));
        assert_eq!(reply(&antigravity("resume")).trim(), "marigold");
        let turns = antigravity("command");
        let ended = turns
            .iter()
            .filter(|event| matches!(event, AgentEvent::TurnEnded(TurnOutcome::Completed)))
            .count();
        assert_eq!(ended, 2);
    }

    /// Vortex's tools are named as Claude Code names them, and the ones it
    /// does not ask about run without the prompt Antigravity would show.
    #[test]
    fn antigravity_runs_vortex_tools_without_asking() {
        for name in ["mcp", "mcp_permission"] {
            let events = antigravity(name);
            assert!(events.iter().any(|event| matches!(event, AgentEvent::ToolCall(call) if call.name == "mcp__vortex__page_title")), "{name}");
            assert!(events.iter().any(|event| matches!(event, AgentEvent::ToolResult { output, .. } if output.contains("The page is titled Vortex."))), "{name}");
            assert!(
                !events
                    .iter()
                    .any(|event| matches!(event, AgentEvent::PermissionRequest(_))),
                "{name}"
            );
        }
    }
}
