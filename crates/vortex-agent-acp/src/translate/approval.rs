//! What the agent asks the user, and the answers it hears.

use std::{collections::HashMap, path::Path};

use serde_json::{Value, json};
use vortex_agent::{AgentEvent, Decision, PermissionMode, PermissionRequest, Remember, RuleScope};

use super::{Step, Translator};
use crate::{
    Agent, content, patch,
    questions::{self, Field},
    rpc, tools,
};

/// The agent's requests that wait for the user, by the id the chat has them
/// under.
#[derive(Debug, Default)]
pub(super) struct Waiting(HashMap<String, (Value, Asks)>);

#[derive(Debug)]
enum Asks {
    /// To allow something, with the options offered for it.
    Permission(Vec<Value>),
    /// To fill in a form.
    Form(Vec<Field>),
}

impl Waiting {
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    /// The answers for a turn the user stops.
    pub(super) fn cancelled(&mut self) -> Vec<Value> {
        let asked = self.0.drain().map(|(_, (id, asks))| {
            let result = match asks {
                Asks::Permission(_) => json!({ "outcome": { "outcome": "cancelled" } }),
                Asks::Form(_) => json!({ "action": "cancel" }),
            };
            rpc::response(id, result)
        });
        asked.collect()
    }
}

impl Translator {
    pub(super) fn on_request(&mut self, id: Value, method: &str, params: &Value) -> Step {
        match method {
            "session/request_permission" => self.on_permission(id, params),
            "elicitation/create" => self.on_form(id, params),
            _ => Step::out(json!({ "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": format!("Vortex does not answer {method}") } })),
        }
    }

    fn on_permission(&mut self, id: Value, params: &Value) -> Step {
        let mut request = permission(&id, params, Path::new(&self.start.cwd));
        self.subagents.sign(&mut request, &params["toolCall"]);
        let options = content::array(&params["options"]).to_vec();
        let may_allow = (self.approval == PermissionMode::BypassPermissions
            || self.unasked(&request.tool))
            && options.iter().any(|option| option["kind"] == "allow_once");
        let key = request.id.clone();
        (self.waiting.0).insert(key.clone(), (id, Asks::Permission(options)));
        if may_allow {
            return self.decide(&key, &Decision::Allow);
        }
        Step::event(AgentEvent::PermissionRequest(request))
    }

    fn on_form(&mut self, id: Value, params: &Value) -> Step {
        let Some((mut request, fields)) = questions::ask(&id, params) else {
            return Step::out(rpc::response(id, json!({ "action": "decline" })));
        };
        self.subagents.sign(&mut request, params);
        (self.waiting.0).insert(request.id.clone(), (id, Asks::Form(fields)));
        Step::event(AgentEvent::PermissionRequest(request))
    }

    pub(super) fn decide(&mut self, request_id: &str, decision: &Decision) -> Step {
        let Some((id, asks)) = self.waiting.0.remove(request_id) else {
            return Step::default();
        };
        let result = match asks {
            Asks::Permission(options) => json!({ "outcome": outcome(&options, decision) }),
            Asks::Form(fields) => questions::answer(&fields, decision),
        };
        Step::out(rpc::response(id, result))
    }

    /// Whether `tool` is one of Vortex's own that needs no asking. Antigravity
    /// asks before every MCP call in its plain mode, which would put a
    /// prompt on each of Vortex's tools; the ones Vortex asks about itself
    /// (`ToolServer::asking`) still reach the user.
    fn unasked(&self, tool: &str) -> bool {
        let Some(tools) = self
            .start
            .tools
            .as_ref()
            .filter(|_| self.start.agent == Agent::Antigravity)
        else {
            return false;
        };
        let prefix = format!("mcp__{}__", tools.name);
        tool.strip_prefix(&prefix)
            .is_some_and(|name| !tools.asking.iter().any(|asking| asking == name))
    }
}

/// The option of `options` that `decision` picks.
fn outcome(options: &[Value], decision: &Decision) -> Value {
    let kind = match decision {
        Decision::AllowAlways(RuleScope::Project) => "allow_always",
        Decision::Allow | Decision::Answer(_) | Decision::AllowAlways(_) => "allow_once",
        Decision::Deny { .. } => "reject_once",
    };
    let option = options.iter().find(|option| option["kind"] == kind);
    match option.and_then(|option| option["optionId"].as_str()) {
        Some(option) => json!({ "outcome": "selected", "optionId": option }),
        None => json!({ "outcome": "cancelled" }),
    }
}

fn permission(id: &Value, params: &Value, root: &Path) -> PermissionRequest {
    let asked = &params["toolCall"];
    let (tool, input) = asks(asked, root);
    PermissionRequest {
        id: id.to_string(),
        tool,
        description: reason(asked).or_else(|| Some(input["description"].as_str()?.to_owned())),
        input,
        remember: content::array(&params["options"])
            .iter()
            .any(|option| option["kind"] == "allow_always")
            .then_some(Remember::ProjectRule),
        questions: Vec::new(),
        subagent: None,
    }
}

/// What is to be allowed: the change to the files when the agent shows it,
/// a folder outside the project, or the call itself.
fn asks(asked: &Value, root: &Path) -> (String, Value) {
    let texts = patch::texts(asked);
    let patches = !tools::patch_text(asked).is_empty();
    if texts.is_empty() {
        return outside(asked, root).unwrap_or_else(|| tools::named(asked));
    }
    if let [only] = texts.as_slice() {
        let (tool, input) = only.as_call(patches);
        return (tool.to_owned(), input);
    }
    let changes = texts.iter().map(|texts| {
        let (tool, mut input) = texts.as_call(patches);
        input["tool"] = tool.into();
        input
    });
    let changes: Vec<Value> = changes.collect();
    ("Edit".to_owned(), json!({ "changes": changes }))
}

/// The folder outside the project a call that shows no change wants to work
/// in: `OpenCode` asks for it apart, before what is done there.
fn outside(asked: &Value, root: &Path) -> Option<(String, Value)> {
    let files = tools::files(asked);
    let file = Path::new(files.first()?);
    if file.starts_with(root) {
        return None;
    }
    let folder = || file.parent().unwrap_or(file).to_string_lossy();
    let access = match asked["kind"].as_str() {
        Some("read") => json!({ "read": [folder()] }),
        Some("edit") => json!({ "write": [folder()] }),
        // Named after no tool, it is the folder itself.
        _ if asked["name"].is_null() => json!({ "write": [file.to_string_lossy()] }),
        _ => return None,
    };
    Some(("RequestAccess".to_owned(), access))
}

/// Why the agent asks, when it says.
fn reason(asked: &Value) -> Option<String> {
    let parts = content::array(&asked["content"]).iter();
    let mut words = parts.filter_map(|part| part["content"]["text"].as_str());
    words.next().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(call: &Value) -> PermissionRequest {
        let params = json!({ "toolCall": call, "options": [] });
        permission(&json!(1), &params, Path::new("/work"))
    }

    #[test]
    fn a_folder_no_tool_is_named_for_is_asked_for_as_access() {
        let request = asked(&json!({ "title": "/shared", "kind": "other",
            "locations": [{ "path": "/shared" }] }));
        assert_eq!(request.tool, "RequestAccess");
        assert_eq!(request.input, json!({ "write": ["/shared"] }));
    }

    #[test]
    fn a_reason_is_told_beside_what_is_asked() {
        let reason = json!([{ "type": "content", "content": { "type": "text",
            "text": "This deploys to production." } }]);
        let request = asked(
            &json!({ "name": "deploy", "title": "deploy", "kind": "other",
            "content": reason, "rawInput": { "to": "prod" } }),
        );
        assert_eq!(
            request.description.as_deref(),
            Some("This deploys to production.")
        );
        assert_eq!(request.tool, "deploy");
        let plain = asked(&json!({ "name": "shell", "title": "ls", "kind": "execute",
            "rawInput": { "command": "ls" } }));
        assert_eq!(plain.description, None, "the command is told once");
    }
}
