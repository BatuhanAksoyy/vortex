//! The tools agents get, and what they hand back.

use serde_json::{Value, json};

use crate::{
    browse::Browse,
    browser_tools,
    settings_tools::{self, SettingsCall},
    terminal_tools::{self, TerminalCall},
    window_tools::{self, WindowCall},
};

/// What an agent asks of Vortex.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Browse(Browse),
    /// Commit `paths`, or every change when empty, with `message`; in
    /// `folder` when the agent works outside its project folder.
    Commit {
        message: String,
        paths: Vec<String>,
        folder: Option<String>,
    },
    Settings(SettingsCall),
    Terminal(TerminalCall),
    Window(WindowCall),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Text(String),
    Image { media_type: String, data: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub content: Vec<Content>,
    pub error: bool,
}

impl Reply {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            content: vec![Content::Text(text.into())],
            error: false,
        }
    }

    pub fn failed(text: impl Into<String>) -> Self {
        Self {
            error: true,
            ..Self::text(text)
        }
    }
}

pub(crate) fn list() -> Value {
    let mut tools = browser_tools::list();
    tools.push(commit_tool());
    tools.extend(settings_tools::list());
    tools.extend(terminal_tools::list());
    tools.extend(window_tools::list());
    Value::Array(tools)
}

/// The tools the harness asks about before they run.
pub(crate) fn asking() -> Vec<String> {
    let asking = terminal_tools::ASKING.iter().copied();
    let asking = asking.chain([window_tools::ASKING]);
    asking.map(str::to_owned).collect()
}

/// Every tool's name.
pub(crate) fn names() -> Vec<String> {
    let tools = list();
    let tools = tools.as_array().map_or(&[][..], Vec::as_slice);
    let names = tools.iter().filter_map(|tool| tool["name"].as_str());
    names.map(str::to_owned).collect()
}

fn commit_tool() -> Value {
    tool(
        "commit",
        "Commits changes in the project's repository with `message`; use it instead of `git commit`. Without `paths` every change is committed, new files too; with them only those files, relative to the project folder. Working in another checkout of the repository, such as a worktree, give its absolute path as `folder`; `paths` are then relative to it. Write the message as the project's history does: a short first line, a blank line, then why. Do not credit yourself or any tool in it. Vortex takes such lines out, checks the message against the project's rules and may show it to the user to approve or edit first; the call waits for that and says what was committed, or why not.",
        &json!({
            "message": {"type": "string"},
            "paths": {"type": "array", "items": {"type": "string"}},
            "folder": {"type": "string"},
        }),
        &["message"],
    )
}

pub(crate) fn tool(name: &str, description: &str, properties: &Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required},
    })
}

/// The call `name` makes with `arguments`, or what is wrong with it.
pub(crate) fn parse(name: &str, arguments: &Value) -> Result<Request, String> {
    if name == "commit" {
        return commit(arguments);
    }
    if let Some(call) = settings_tools::parse(name, arguments) {
        return call;
    }
    if let Some(call) = terminal_tools::parse(name, arguments) {
        return call;
    }
    if let Some(call) = window_tools::parse(name, arguments) {
        return call;
    }
    browser_tools::parse(name, arguments).map(Request::Browse)
}

fn commit(arguments: &Value) -> Result<Request, String> {
    let message = arguments["message"].as_str();
    let message = message.ok_or_else(|| "`message` must be a string".to_owned())?;
    let paths = match &arguments["paths"] {
        Value::Null => Vec::new(),
        Value::Array(paths) => paths
            .iter()
            .map(|path| path.as_str().map(str::to_owned))
            .collect::<Option<_>>()
            .ok_or_else(|| "`paths` must be a list of strings".to_owned())?,
        _ => return Err("`paths` must be a list of strings".to_owned()),
    };
    let folder = match &arguments["folder"] {
        Value::Null => None,
        Value::String(folder) => Some(folder.clone()),
        _ => return Err("`folder` must be a string".to_owned()),
    };
    Ok(Request::Commit {
        message: message.to_owned(),
        paths,
        folder,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_tool_can_be_called() {
        let arguments = json!({
            "url": "x", "ref": 1, "text": "x", "key": "x", "expression": "x",
            "question": "device", "accept": true, "message": "x", "value": 1,
            "command": "x", "terminal": 1, "action": "list",
            "size": "phone", "option": "x", "path": "x", "session": 1,
        });
        let tools = list();
        for tool in tools.as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            assert!(parse(name, &arguments).is_ok(), "{name}");
        }
    }

    #[test]
    fn wrong_arguments_are_explained() {
        let committed = parse("commit", &json!({"message": "Fix", "paths": ["a.rs"]}));
        let expected = Request::Commit {
            message: "Fix".into(),
            paths: vec!["a.rs".into()],
            folder: None,
        };
        assert_eq!(committed, Ok(expected));
        let elsewhere = parse("commit", &json!({"message": "Fix", "folder": "/w/one"}));
        let expected = Request::Commit {
            message: "Fix".into(),
            paths: Vec::new(),
            folder: Some("/w/one".into()),
        };
        assert_eq!(elsewhere, Ok(expected));
        let wrong = parse("commit", &json!({"message": "Fix", "folder": 3})).unwrap_err();
        assert!(wrong.contains("`folder`"), "{wrong}");
        let wrong = parse("commit", &json!({"message": "Fix", "paths": "a.rs"})).unwrap_err();
        assert!(wrong.contains("`paths`"), "{wrong}");
    }
}
