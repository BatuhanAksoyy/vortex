//! The agents' tools by the names Vortex draws them with. Each harness has
//! its own names for reading, changing and searching files; the chat knows
//! Claude Code's, so a call is told by those, with its arguments under the
//! keys they have there.

use serde_json::{Map, Value, json};
use vortex_agent::ToolCall;

use crate::{content, patch};

/// The calls `update` reports: one, or for a patch one for each file it
/// changes.
#[must_use]
pub fn calls(update: &Value) -> Vec<ToolCall> {
    let id = update["toolCallId"].as_str().unwrap_or_default();
    let changes = patch::sections(patch_text(update));
    if changes.is_empty() {
        let (name, input) = named(update);
        return vec![call(id.to_owned(), name, input)];
    }
    let changes = changes.into_iter().enumerate();
    changes
        .map(|(index, section)| {
            let (name, input) = section.as_call(&files(update));
            call(patch::part_id(id, index), name.to_owned(), input)
        })
        .collect()
}

fn call(id: String, name: String, input: Value) -> ToolCall {
    ToolCall {
        id,
        parent: None,
        name,
        input,
    }
}

/// What a patch tool was given; empty for another tool.
pub fn patch_text(update: &Value) -> &str {
    update["rawInput"]["patchText"].as_str().unwrap_or_default()
}

/// The call of `update` by Vortex's name for it, with its arguments.
#[must_use]
pub fn named(update: &Value) -> (String, Value) {
    let input = &update["rawInput"];
    if let Some(command) = command(update) {
        return ("Bash".to_owned(), with_command(command, input));
    }
    if let Some(call) = mcp_call(input) {
        return call;
    }
    let own = own_name(update).to_lowercase();
    let known = KNOWN.iter().find(|(theirs, ..)| *theirs == own);
    let Some((_, name, keys)) = known else {
        return by_kind(update).unwrap_or_else(|| (own_name(update).to_owned(), input.clone()));
    };
    let mut given = Map::new();
    for (theirs, ours) in *keys {
        if let Some(value) = input.get(theirs) {
            given.insert((*ours).to_owned(), value.clone());
        }
    }
    if given.contains_key("file_path")
        && let [file, ..] = files(update).as_slice()
    {
        given.insert("file_path".to_owned(), json!(file));
    }
    match *name {
        "Agent" => agent(input, given),
        "Script" => script(input, given),
        name => (name.to_owned(), given.into()),
    }
}

/// A tool's name at the agent, Vortex's for it, and the arguments worth
/// telling, each with the key Vortex reads it under.
type Known = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const KNOWN: &[Known] = &[
    (
        "read",
        "Read",
        &[
            ("path", "file_path"),
            ("offset", "offset"),
            ("limit", "limit"),
        ],
    ),
    ("read_file", "Read", &[("Path", "file_path")]),
    (
        "edit",
        "Edit",
        &[
            ("path", "file_path"),
            ("oldString", "old_string"),
            ("newString", "new_string"),
        ],
    ),
    (
        "write",
        "Write",
        &[("path", "file_path"), ("content", "content")],
    ),
    (
        "grep",
        "Grep",
        &[
            ("pattern", "pattern"),
            ("path", "path"),
            ("include", "glob"),
        ],
    ),
    ("glob", "Glob", &[("pattern", "pattern"), ("path", "path")]),
    ("webfetch", "WebFetch", &[("url", "url")]),
    ("websearch", "WebSearch", &[("query", "query")]),
    ("question", "AskUserQuestion", &[("questions", "questions")]),
    ("skill", "Skill", &[("id", "skill")]),
    (
        "subagent",
        "Agent",
        &[
            ("description", "description"),
            ("prompt", "prompt"),
            ("agent", "subagent_type"),
        ],
    ),
    ("execute", "Script", &[("code", "code")]),
];

/// A subagent, or more words for one that was started before.
fn agent(input: &Value, mut given: Map<String, Value>) -> (String, Value) {
    if input["sessionID"].is_string() {
        let words = json!({ "summary": input["description"], "message": input["prompt"] });
        return ("SendMessage".to_owned(), words);
    }
    // It outlives the turn that started it, also one that is stopped.
    given.insert("run_in_background".to_owned(), true.into());
    ("Agent".to_owned(), given.into())
}

/// A script the model wrote to call tools with. One that calls a single tool
/// of an MCP server is drawn as that call.
fn script(input: &Value, given: Map<String, Value>) -> (String, Value) {
    let code = input["code"].as_str().unwrap_or_default();
    let mut called: Vec<&str> = code.split("tools.").skip(1).map(path).collect();
    called.dedup();
    let name = match called.as_slice() {
        [only] => only.split_once('.').map(|(server, tool)| {
            let tool = tool.replace('.', "_");
            format!("mcp__{server}__{tool}")
        }),
        _ => None,
    };
    (name.unwrap_or_else(|| "Script".to_owned()), given.into())
}

/// The names and dots `code` begins with.
fn path(code: &str) -> &str {
    let end = code.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')));
    code[..end.unwrap_or(code.len())].trim_end_matches('.')
}

/// The command of a shell call; each agent keeps it under its own key.
fn command(update: &Value) -> Option<&str> {
    if update["kind"] != "execute" {
        return None;
    }
    let input = &update["rawInput"];
    let mut keys = ["command", "CommandLine"].into_iter();
    keys.find_map(|key| input[key].as_str())
}

fn with_command(command: &str, input: &Value) -> Value {
    let mut told = json!({ "command": command });
    let mut keys = ["description", "toolSummary"].into_iter();
    if let Some(what) = keys.find_map(|key| input[key].as_str()) {
        told["description"] = what.into();
    }
    told
}

/// Antigravity calls an MCP server's tool through one tool of its own, naming
/// the server and tool in its input; Vortex draws it as the tool itself, as
/// Claude Code names it.
fn mcp_call(input: &Value) -> Option<(String, Value)> {
    let server = input["ServerName"].as_str()?;
    let tool = input["ToolName"].as_str()?;
    Some((format!("mcp__{server}__{tool}"), input["Arguments"].clone()))
}

/// A tool Vortex does not know, by what the protocol says it does.
fn by_kind(update: &Value) -> Option<(String, Value)> {
    let files = files(update);
    let file = files.first()?;
    let name = match update["kind"].as_str()? {
        "read" => "Read",
        "edit" => "Edit",
        _ => return None,
    };
    Some((name.to_owned(), json!({ "file_path": file })))
}

fn own_name(update: &Value) -> &str {
    let named = update["name"].as_str().or_else(|| update["title"].as_str());
    named.unwrap_or("tool")
}

/// The files and folders a call works on, by their whole paths.
#[must_use]
pub fn files(update: &Value) -> Vec<String> {
    let places = content::array(&update["locations"]).iter();
    places
        .filter_map(|place| place["path"].as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn only(update: &Value) -> (String, Value) {
        named(update)
    }

    #[test]
    fn a_shell_call_is_drawn_as_bash() {
        let (name, input) = only(&json!({ "name": "shell", "kind": "execute",
            "rawInput": { "command": "echo vortex", "cwd": "/work", "description": "Says it" } }));
        assert_eq!(name, "Bash");
        assert_eq!(
            input,
            json!({ "command": "echo vortex", "description": "Says it" })
        );
        let (_, input) = only(&json!({ "name": "run_command", "kind": "execute",
            "rawInput": { "CommandLine": "ls", "WaitMsBeforeAsync": 5000 } }));
        assert_eq!(input, json!({ "command": "ls" }));
    }

    #[test]
    fn a_connected_apps_tool_goes_by_its_own_name() {
        let (name, input) = only(&json!({ "name": "call_mcp_tool", "kind": "execute",
            "rawInput": { "ServerName": "vortex", "ToolName": "page_title", "Arguments": { "a": 1 } } }));
        assert_eq!(
            (name.as_str(), input),
            ("mcp__vortex__page_title", json!({ "a": 1 }))
        );
        let script = |code: &str| {
            let update = json!({ "name": "execute", "rawInput": { "code": code } });
            named(&update).0
        };
        assert_eq!(
            script("return await tools.vortex.page_title();"),
            "mcp__vortex__page_title"
        );
        assert_eq!(
            script("await tools.a.one(); await tools.b.two();"),
            "Script"
        );
        assert_eq!(script("return 1 + 1;"), "Script");
    }

    #[test]
    fn a_tool_of_no_known_name_goes_by_what_it_does() {
        let update = json!({ "name": "replace_file_content", "kind": "edit",
            "locations": [{ "path": "/work/a.rs" }], "rawInput": { "TargetFile": "/work/a.rs" } });
        assert_eq!(
            only(&update),
            ("Edit".to_owned(), json!({ "file_path": "/work/a.rs" }))
        );
        let (name, _) = only(&json!({ "name": "todo", "kind": "other", "rawInput": {} }));
        assert_eq!(name, "todo");
    }

    #[test]
    fn words_for_a_subagent_that_runs_are_a_message_to_it() {
        let (name, input) = only(&json!({ "name": "subagent", "rawInput": {
            "sessionID": "ses_1", "description": "Ask more", "prompt": "And the tests?" } }));
        assert_eq!(name, "SendMessage");
        assert_eq!(input["message"], "And the tests?");
    }
}
