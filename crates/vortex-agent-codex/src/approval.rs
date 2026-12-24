//! Approvals: how a permission mode maps onto Codex's approval policy and
//! sandbox, the server's approval requests as permission cards, and the
//! user's decision as the response.

use serde_json::{Value, json};
use vortex_agent::{AgentEvent, Decision, PermissionMode, PermissionRequest, Remember, RuleScope};

use crate::{
    items,
    protocol::{CommandExecutionRequestApprovalParams, FileChangeRequestApprovalParams},
    questions::{self, Asked},
    rpc,
    translate::{Step, Translator, decode},
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Kind {
    /// A command; the words of the rule an "always" answer adds.
    Command(Option<Vec<String>>),
    FileChange,
    /// A tool of an MCP server that asks before it runs.
    McpTool,
    Questions(Asked),
}

/// The approval policy and sandbox mode for `mode`. Codex has no mode of
/// its own for most of Vortex's: asking before edits asks for every command
/// not known to be safe and every change; editing automatically lets the
/// model write in the folder and asks only to step outside it.
pub fn policy(mode: PermissionMode) -> (&'static str, &'static str) {
    match mode {
        PermissionMode::AskBeforeEdits => ("untrusted", "workspace-write"),
        PermissionMode::EditAutomatically | PermissionMode::Auto => {
            ("on-request", "workspace-write")
        }
        PermissionMode::Plan => ("on-request", "read-only"),
        PermissionMode::DontAsk => ("never", "workspace-write"),
        PermissionMode::BypassPermissions => ("never", "danger-full-access"),
    }
}

/// Who answers Codex's approval requests in `mode`. In Auto, Codex's own
/// auto review weighs each request, MCP tool calls included, and only what
/// it cannot settle reaches the user.
pub fn reviewer(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Auto => "auto_review",
        _ => "user",
    }
}

/// The sandbox as `turn/start` takes it, for the same mode.
pub fn sandbox_policy(mode: PermissionMode) -> Value {
    match policy(mode).1 {
        "read-only" => json!({ "type": "readOnly" }),
        "danger-full-access" => json!({ "type": "dangerFullAccess" }),
        _ => json!({ "type": "workspaceWrite" }),
    }
}

impl Translator {
    pub(crate) fn on_request(&mut self, id: Value, method: &str, params: Value) -> Step {
        let mut events = Vec::new();
        let asked = match method {
            "item/commandExecution/requestApproval" => {
                decode::<CommandExecutionRequestApprovalParams>(params).map(command_card)
            }
            "item/fileChange/requestApproval" => decode::<FileChangeRequestApprovalParams>(params)
                .map(|asked| self.change_card(&asked)),
            "mcpServer/elicitation/request" => tool_card(&params),
            "item/tool/requestUserInput" => decode(params).map(|asked| {
                let (call, card, asked) = questions::ask(asked);
                events.push(AgentEvent::ToolCall(call));
                (card, Kind::Questions(asked))
            }),
            _ => None,
        };
        let Some((mut card, kind)) = asked else {
            return Step {
                out: vec![rpc::refusal(id, method)],
                ..Step::default()
            };
        };
        card.id = id.to_string();
        self.approvals.insert(card.id.clone(), (id, kind));
        events.push(AgentEvent::PermissionRequest(card));
        Step {
            events,
            ..Step::default()
        }
    }

    fn change_card(&self, asked: &FileChangeRequestApprovalParams) -> (PermissionRequest, Kind) {
        let files = self.changed_files.get(&asked.item_id);
        let file = files
            .and_then(|files| files.first())
            .cloned()
            .unwrap_or_default();
        let card = PermissionRequest {
            id: String::new(),
            tool: "Edit".to_owned(),
            input: json!({ "file_path": file }),
            description: asked.reason.clone(),
            remember: Some(Remember::AcceptEdits),
            questions: Vec::new(),
            subagent: None,
        };
        (card, Kind::FileChange)
    }

    /// The response to approval `request_id`; nothing for one already gone.
    pub(crate) fn decide(&mut self, request_id: &str, decision: &Decision) -> Step {
        let Some((id, kind)) = self.approvals.remove(request_id) else {
            return Step::default();
        };
        let result = match kind {
            Kind::Questions(asked) => return asked.answered(id, decision),
            Kind::McpTool => {
                let allowed = !matches!(decision, Decision::Deny { .. });
                let action = if allowed { "accept" } else { "decline" };
                json!({ "action": action, "content": null })
            }
            Kind::Command(rule) => json!({ "decision": approval(decision, rule) }),
            Kind::FileChange => json!({ "decision": approval(decision, None) }),
        };
        Step {
            out: vec![rpc::response(id, result)],
            ..Step::default()
        }
    }
}

/// Codex's word for `decision`; `rule` is what an "always" answer to a
/// command adds.
fn approval(decision: &Decision, rule: Option<Vec<String>>) -> Value {
    match (decision, rule) {
        (Decision::Allow | Decision::Answer(_), _) => json!("accept"),
        (Decision::AllowAlways(RuleScope::Project | RuleScope::User), Some(rule)) => {
            json!({ "acceptWithExecpolicyAmendment": { "execpolicy_amendment": rule } })
        }
        (Decision::AllowAlways(_), _) => json!("acceptForSession"),
        (Decision::Deny { .. }, _) => json!("decline"),
    }
}

/// An MCP tool call Codex asks about, as the same card a call of Claude's
/// asks with. Other elicitations a server makes are refused.
fn tool_card(params: &Value) -> Option<(PermissionRequest, Kind)> {
    let meta = &params["_meta"];
    if meta["codex_approval_kind"] != "mcp_tool_call" {
        return None;
    }
    let server = params["serverName"].as_str()?;
    let tool = meta["tool_name"].as_str()?;
    let card = PermissionRequest {
        id: String::new(),
        tool: format!("mcp__{server}__{tool}"),
        input: meta["tool_params"].clone(),
        description: params["message"].as_str().map(str::to_owned),
        remember: None,
        questions: Vec::new(),
        subagent: None,
    };
    Some((card, Kind::McpTool))
}

fn command_card(asked: CommandExecutionRequestApprovalParams) -> (PermissionRequest, Kind) {
    let command = (asked.command_actions.as_deref())
        .and_then(|actions| match actions {
            [only] => Some(only),
            _ => None,
        })
        .and_then(items::action_command)
        .map(str::to_owned)
        .or(asked.command)
        .unwrap_or_default();
    let rule = asked.proposed_execpolicy_amendment;
    let card = PermissionRequest {
        id: String::new(),
        tool: "Bash".to_owned(),
        input: json!({ "command": command }),
        description: asked.reason,
        remember: rule
            .clone()
            .map(|words| Remember::Rules(vec![words.join(" ")])),
        questions: Vec::new(),
        subagent: None,
    };
    (card, Kind::Command(rule))
}
