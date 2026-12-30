//! Approvals: how a permission mode maps onto Codex's approval policy and
//! sandbox, the server's approval requests as permission cards, and the
//! user's decision as the response.

use std::path::Path;

use serde_json::{Value, json};
use vortex_agent::{AgentEvent, Decision, PermissionMode, PermissionRequest, Remember};

use crate::{
    items::{self, FileChange},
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
    /// Access beyond the sandbox, as the model asked for it.
    Access(Value),
    /// The plan a turn ended with; Codex itself asks nothing about it.
    Plan,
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

/// The sandbox as `turn/start` takes it, for the same mode. `config` is what
/// `config/read` answered: Codex takes a field left out for its default, not
/// for what the user's config says.
pub fn sandbox_policy(mode: PermissionMode, config: &Value) -> Value {
    match policy(mode).1 {
        "read-only" => json!({ "type": "readOnly" }),
        "danger-full-access" => json!({ "type": "dangerFullAccess" }),
        _ => {
            let own = &config["config"]["sandbox_workspace_write"];
            let mut policy = json!({ "type": "workspaceWrite" });
            for (name, key) in [
                ("writableRoots", "writable_roots"),
                ("networkAccess", "network_access"),
                ("excludeSlashTmp", "exclude_slash_tmp"),
                ("excludeTmpdirEnvVar", "exclude_tmpdir_env_var"),
            ] {
                if let Some(value) = own.get(key).filter(|value| !value.is_null()) {
                    policy[name] = value.clone();
                }
            }
            policy
        }
    }
}

impl Translator {
    pub(crate) fn on_request(&mut self, id: Value, method: &str, params: Value) -> Step {
        let mut events = Vec::new();
        let thread = params["threadId"].as_str().unwrap_or_default().to_owned();
        let asked = match method {
            "item/commandExecution/requestApproval" => {
                decode::<CommandExecutionRequestApprovalParams>(params).map(command_card)
            }
            "item/fileChange/requestApproval" => {
                let Some(asked) = decode::<FileChangeRequestApprovalParams>(params) else {
                    return Step::refused(id, method);
                };
                if self.may_change(&asked) {
                    return Step::answer(rpc::response(id, json!({ "decision": "accept" })));
                }
                Some(self.change_card(&asked))
            }
            "item/permissions/requestApproval" => Some(access_card(&params)),
            "mcpServer/elicitation/request" => tool_card(&params),
            "item/tool/requestUserInput" => decode(params).map(|asked| {
                let (call, card, asked) = questions::ask(asked);
                events.push(AgentEvent::ToolCall(call));
                (card, Kind::Questions(asked))
            }),
            _ => None,
        };
        let Some((mut card, kind)) = asked else {
            return Step::refused(id, method);
        };
        card.id = id.to_string();
        card.subagent = self.subagents.call(&thread);
        self.approvals.insert(card.id.clone(), (id, kind));
        events.push(AgentEvent::PermissionRequest(card));
        Step {
            events,
            ..Step::default()
        }
    }

    /// Whether the user no longer wants to be asked about `asked`: they went
    /// on to accepting edits while the turn runs, which keeps the policy it
    /// started with.
    fn may_change(&self, asked: &FileChangeRequestApprovalParams) -> bool {
        let files = self.changed_files.get(&asked.item_id);
        let inside = |file: &FileChange| Path::new(&file.path).starts_with(&self.start.cwd);
        match self.start.mode {
            PermissionMode::BypassPermissions => true,
            PermissionMode::EditAutomatically => {
                asked.grant_root.is_none() && files.is_some_and(|files| files.iter().all(inside))
            }
            _ => false,
        }
    }

    fn change_card(&self, asked: &FileChangeRequestApprovalParams) -> (PermissionRequest, Kind) {
        let files = self.changed_files.get(&asked.item_id);
        let files = files.map_or(&[][..], Vec::as_slice);
        let (tool, input) = match files {
            [only] => (only.tool, only.input.clone()),
            several => {
                let named = several.iter().map(|file| {
                    let mut input = file.input.clone();
                    input["tool"] = json!(file.tool);
                    input
                });
                ("Edit", json!({ "changes": named.collect::<Vec<_>>() }))
            }
        };
        let card = PermissionRequest {
            id: String::new(),
            tool: tool.to_owned(),
            input,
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
        let edits_from_now_on =
            kind == Kind::FileChange && matches!(decision, Decision::AllowAlways(_));
        let result = match kind {
            Kind::Plan => return self.plan_decided(request_id.to_owned(), decision),
            Kind::Questions(asked) => return asked.answered(id, decision),
            Kind::McpTool => json!({ "action": plain_answer(decision), "content": null }),
            Kind::Access(wanted) => granted(decision, wanted),
            Kind::Command(rule) => json!({ "decision": command_answer(decision, rule) }),
            Kind::FileChange => json!({ "decision": plain_answer(decision) }),
        };
        let mut step = Step::answer(rpc::response(id, result));
        if edits_from_now_on {
            self.start.mode = PermissionMode::EditAutomatically;
            step.events.push(AgentEvent::ModeChanged(self.start.mode));
        }
        step
    }
}

/// Codex's word for a plain yes or no.
fn plain_answer(decision: &Decision) -> &'static str {
    match decision {
        Decision::Deny { .. } => "decline",
        _ => "accept",
    }
}

/// Codex's word for `decision` on a command; `rule` is what an "always"
/// answer adds.
fn command_answer(decision: &Decision, rule: Option<Vec<String>>) -> Value {
    match (decision, rule) {
        (Decision::AllowAlways(_), Some(rule)) => {
            json!({ "acceptWithExecpolicyAmendment": { "execpolicy_amendment": rule } })
        }
        _ => json!(plain_answer(decision)),
    }
}

/// The access the model asked for, or none of it.
fn granted(decision: &Decision, wanted: Value) -> Value {
    let (permissions, scope) = match decision {
        Decision::Deny { .. } => (json!({}), "turn"),
        Decision::AllowAlways(_) => (wanted, "session"),
        _ => (wanted, "turn"),
    };
    json!({ "permissions": permissions, "scope": scope })
}

/// The model asks for more than its sandbox lets it: folders to read or
/// write in, or the network.
fn access_card(params: &Value) -> (PermissionRequest, Kind) {
    let wanted = &params["permissions"];
    let files = &wanted["fileSystem"];
    let paths = |kind: &str| {
        let paths = files[kind].as_array().map_or(&[][..], Vec::as_slice);
        let paths = paths.iter().filter_map(Value::as_str);
        paths.map(str::to_owned).collect::<Vec<_>>()
    };
    let card = PermissionRequest {
        id: String::new(),
        tool: "RequestAccess".to_owned(),
        input: json!({
            "write": paths("write"),
            "read": paths("read"),
            "network": wanted["network"]["enabled"] == true,
        }),
        description: params["reason"].as_str().map(str::to_owned),
        remember: Some(Remember::Session),
        questions: Vec::new(),
        subagent: None,
    };
    (card, Kind::Access(wanted.clone()))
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
            .map(|words| Remember::RulesEverywhere(vec![format!("Bash({}:*)", words.join(" "))])),
        questions: Vec::new(),
        subagent: None,
    };
    (card, Kind::Command(rule))
}
