//! The tools that show the user something in Vortex's window: a file, its
//! changes, another session. One starts a session beside the agent's own.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::tools::{Request, tool};

/// What an agent asks of the window its chat is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowCall {
    OpenFile {
        path: PathBuf,
        /// From 0.
        line: Option<u32>,
    },
    /// What git says changed: in `path`, or everything.
    ShowChanges {
        path: Option<PathBuf>,
    },
    ListSessions,
    ShowSession {
        /// Its number, from the list.
        session: usize,
        /// Beside the agent's own, rather than in its place.
        beside: bool,
    },
    StartSession {
        message: String,
        /// What to call the worktree it works in; without one it works in
        /// the project's folder.
        worktree: Option<String>,
    },
}

/// The tool that starts another agent, which the harness asks about.
pub(crate) const ASKING: &str = "session_start";

pub(crate) fn list() -> [Value; 5] {
    [
        tool(
            "open_file",
            "Opens a file in Vortex's editor beside the chat, at `line` when given, for the user to look at. Use it when they ask to see a file or a place in one. `path` is relative to the session's folder or whole.",
            &json!({
                "path": {"type": "string"},
                "line": {"type": "integer", "description": "Counted from 1"},
            }),
            &["path"],
        ),
        tool(
            "show_changes",
            "Shows the user the project's uncommitted changes on Vortex's Changes page: the diff of `path`, or without it the list of every change.",
            &json!({"path": {"type": "string"}}),
            &[],
        ),
        tool(
            "session_list",
            "The sessions open in this window on this project and its worktrees, with their numbers, agents, folders and whether they work, wait for the user or are idle.",
            &json!({}),
            &[],
        ),
        tool(
            "session_show",
            "Shows the user another of the project's sessions, by its number from session_list: \"right\" of this one (the default), or as the \"tab\" in this one's place. Only when they ask for it.",
            &json!({
                "session": {"type": "integer"},
                "place": {"type": "string", "enum": ["right", "tab"]},
            }),
            &["session"],
        ),
        tool(
            ASKING,
            "Starts another session of your kind in a tab of its own, with `message` as its first message, and returns at once: it works by itself, in the user's name and on their limits, and does not report back to you. With `worktree`, a short name such as \"fix-login\", it works in a new git worktree on a branch of that name. Only when the user asks for one. Say in `message` all it needs to know; it sees nothing of this conversation.",
            &json!({
                "message": {"type": "string"},
                "worktree": {"type": "string"},
            }),
            &["message"],
        ),
    ]
}

/// The window call `name` makes, if it is one.
pub(crate) fn parse(name: &str, arguments: &Value) -> Option<Result<Request, String>> {
    let call = match name {
        "open_file" => open_file(arguments),
        "show_changes" => text(arguments, "path").map(|path| WindowCall::ShowChanges {
            path: path.map(PathBuf::from),
        }),
        "session_list" => Ok(WindowCall::ListSessions),
        "session_show" => show_session(arguments),
        ASKING => start_session(arguments),
        _ => return None,
    };
    Some(call.map(Request::Window))
}

fn open_file(arguments: &Value) -> Result<WindowCall, String> {
    Ok(WindowCall::OpenFile {
        path: needed(arguments, "path")?.into(),
        line: match number(arguments, "line")? {
            Some(0) => return Err("`line` counts from 1".to_owned()),
            line => line.map(|line| line - 1),
        },
    })
}

fn show_session(arguments: &Value) -> Result<WindowCall, String> {
    let session = number(arguments, "session")?;
    let session = session.ok_or_else(|| "`session` must be a number from the list".to_owned())?;
    let beside = match text(arguments, "place")?.as_deref() {
        None | Some("right") => true,
        Some("tab") => false,
        Some(_) => return Err("`place` must be right or tab".to_owned()),
    };
    Ok(WindowCall::ShowSession {
        session: usize::try_from(session).map_err(|_| "no such session".to_owned())?,
        beside,
    })
}

fn start_session(arguments: &Value) -> Result<WindowCall, String> {
    let message = needed(arguments, "message")?;
    let worktree = text(arguments, "worktree")?;
    Ok(WindowCall::StartSession {
        message,
        worktree: worktree.filter(|name| !name.trim().is_empty()),
    })
}

fn needed(arguments: &Value, key: &str) -> Result<String, String> {
    let given = text(arguments, key)?.filter(|given| !given.trim().is_empty());
    given.ok_or_else(|| format!("`{key}` must say something"))
}

fn text(arguments: &Value, key: &str) -> Result<Option<String>, String> {
    match &arguments[key] {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        _ => Err(format!("`{key}` must be a string")),
    }
}

fn number(arguments: &Value, key: &str) -> Result<Option<u32>, String> {
    if arguments[key].is_null() {
        return Ok(None);
    }
    let number = arguments[key].as_u64();
    let number = number.and_then(|number| u32::try_from(number).ok());
    number
        .map(Some)
        .ok_or_else(|| format!("`{key}` must be a whole number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, arguments: &Value) -> Result<WindowCall, String> {
        match parse(name, arguments).expect("a window tool")? {
            Request::Window(call) => Ok(call),
            other => panic!("not for the window: {other:?}"),
        }
    }

    #[test]
    fn a_line_counts_from_one() {
        let opened = call("open_file", &json!({"path": "src/main.rs", "line": 12}));
        let expected = WindowCall::OpenFile {
            path: "src/main.rs".into(),
            line: Some(11),
        };
        assert_eq!(opened, Ok(expected));
        let wrong = json!({"path": "src/main.rs", "line": 0});
        assert!(call("open_file", &wrong).is_err());
        assert!(call("open_file", &json!({"path": " "})).is_err());
    }

    #[test]
    fn a_session_shows_on_the_right_unless_told() {
        let beside = |arguments| match call("session_show", &arguments) {
            Ok(WindowCall::ShowSession { beside, .. }) => Some(beside),
            _ => None,
        };
        assert_eq!(beside(json!({"session": 2})), Some(true));
        assert_eq!(beside(json!({"session": 2, "place": "tab"})), Some(false));
        assert_eq!(beside(json!({"session": 2, "place": "left"})), None);
        assert_eq!(beside(json!({})), None);
    }

    #[test]
    fn a_session_starts_with_something_to_do() {
        assert!(call("session_start", &json!({"message": ""})).is_err());
        let started = call("session_start", &json!({"message": "Go", "worktree": ""}));
        let expected = WindowCall::StartSession {
            message: "Go".into(),
            worktree: None,
        };
        assert_eq!(started, Ok(expected));
    }
}
