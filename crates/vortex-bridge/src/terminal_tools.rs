//! The tools that run commands in the terminals beside the chat, where the
//! user sees them and can stop them.

use serde_json::{Value, json};

use crate::tools::{Request, tool};

/// What an agent asks of the chat's terminals. Terminals are numbered from
/// 1 in each chat, the user's too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalCall {
    /// Types `command` and Enter in terminal `terminal`, or in a new one,
    /// then waits up to `wait` seconds for the output to settle.
    Run {
        command: String,
        terminal: Option<u32>,
        wait: u32,
    },
    /// The last `lines` lines of a terminal, scrollback included.
    Read {
        terminal: u32,
        lines: u32,
    },
    /// Types `text`, then presses `keys` (`ctrl+c`, `enter`, `up`, …).
    Send {
        terminal: u32,
        text: Option<String>,
        keys: Vec<String>,
    },
    List,
    /// Ends a terminal and what runs in it.
    Close {
        terminal: u32,
    },
}

/// The tools that type into a shell, which the harness asks about.
pub(crate) const ASKING: &[&str] = &["terminal_run", "terminal_send"];

const WAIT: u32 = 10;
const MAX_WAIT: u32 = 120;
const LINES: u32 = 80;
const MAX_LINES: u32 = 2000;

pub(crate) fn list() -> [Value; 5] {
    let terminal = json!({"type": "integer", "description": "The terminal's number, from terminal_list or terminal_run"});
    [
        tool(
            "terminal_run",
            "Runs a shell command in a terminal tab beside the session, which the user sees, marked as yours, and can stop with Ctrl+C. Use it for servers, watchers and anything long-running, such as `bun dev`. Without `terminal` it opens a new tab in the project folder; with one of your terminals it types the command there. It waits until the output has been quiet for a second, at most `wait` seconds (default 10, at most 120), and returns the terminal's number, whether the command still runs or how it ended, and the last lines. Read on with terminal_read.",
            &json!({
                "command": {"type": "string"},
                "terminal": terminal,
                "wait": {"type": "integer", "description": "Seconds to wait for output, 0 to return at once"},
            }),
            &["command"],
        ),
        tool(
            "terminal_read",
            "The last lines a terminal shows, scrollback included: `lines` of them (default 80, at most 2000), and whether a command runs there or how the last one ended. Works on the user's terminals too.",
            &json!({"terminal": terminal, "lines": {"type": "integer"}}),
            &["terminal"],
        ),
        tool(
            "terminal_send",
            "Types into one of your terminals: `text` as is, then each of `keys` in order, such as `enter`, `ctrl+c` to stop what runs, `ctrl+d`, `up`, `tab` or `y`. For answering a prompt or stopping a command. Returns the last lines after a moment.",
            &json!({
                "terminal": terminal,
                "text": {"type": "string"},
                "keys": {"type": "array", "items": {"type": "string"}},
            }),
            &["terminal"],
        ),
        tool(
            "terminal_list",
            "The session's terminals: number, title, whether you or the user opened it, and what it runs or how its last command ended.",
            &json!({}),
            &[],
        ),
        tool(
            "terminal_close",
            "Closes one of your terminals, ending its shell and what runs in it.",
            &json!({"terminal": terminal}),
            &["terminal"],
        ),
    ]
}

/// The terminal call `name` makes, if it is one.
pub(crate) fn parse(name: &str, arguments: &Value) -> Option<Result<Request, String>> {
    let terminal = || number(arguments, "terminal");
    let call = match name {
        "terminal_run" => run(arguments),
        "terminal_read" => terminal().map(|terminal| TerminalCall::Read {
            terminal,
            lines: bounded(arguments, "lines", LINES, MAX_LINES),
        }),
        "terminal_send" => send(arguments),
        "terminal_list" => Ok(TerminalCall::List),
        "terminal_close" => terminal().map(|terminal| TerminalCall::Close { terminal }),
        _ => return None,
    };
    Some(call.map(Request::Terminal))
}

fn run(arguments: &Value) -> Result<TerminalCall, String> {
    let command = arguments["command"]
        .as_str()
        .filter(|it| !it.trim().is_empty());
    let command = command.ok_or_else(|| "`command` must be a command to run".to_owned())?;
    let terminal = match &arguments["terminal"] {
        Value::Null => None,
        _ => Some(number(arguments, "terminal")?),
    };
    Ok(TerminalCall::Run {
        command: command.to_owned(),
        terminal,
        wait: bounded(arguments, "wait", WAIT, MAX_WAIT),
    })
}

fn send(arguments: &Value) -> Result<TerminalCall, String> {
    let keys = match &arguments["keys"] {
        Value::Null => Vec::new(),
        Value::Array(keys) => keys
            .iter()
            .map(|key| key.as_str().map(str::to_owned))
            .collect::<Option<_>>()
            .ok_or_else(|| "`keys` must be a list of key names".to_owned())?,
        _ => return Err("`keys` must be a list of key names".to_owned()),
    };
    let text = arguments["text"].as_str().map(str::to_owned);
    if text.is_none() && keys.is_empty() {
        return Err("Give `text`, `keys` or both".to_owned());
    }
    Ok(TerminalCall::Send {
        terminal: number(arguments, "terminal")?,
        text,
        keys,
    })
}

fn number(arguments: &Value, key: &str) -> Result<u32, String> {
    let value = arguments[key]
        .as_u64()
        .and_then(|it| u32::try_from(it).ok());
    value.ok_or_else(|| format!("`{key}` must be a terminal's number"))
}

/// `key` if given, held to `max`; `default` if not.
fn bounded(arguments: &Value, key: &str, default: u32, max: u32) -> u32 {
    let given = arguments[key]
        .as_u64()
        .map(|it| u32::try_from(it).unwrap_or(max));
    given.unwrap_or(default).min(max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, arguments: &Value) -> Result<TerminalCall, String> {
        match parse(name, arguments).unwrap()? {
            Request::Terminal(call) => Ok(call),
            other => panic!("not a terminal call: {other:?}"),
        }
    }

    #[test]
    fn a_run_opens_a_new_terminal_unless_told_which() {
        let run = call("terminal_run", &json!({"command": "bun dev"}));
        let expected = TerminalCall::Run {
            command: "bun dev".into(),
            terminal: None,
            wait: WAIT,
        };
        assert_eq!(run, Ok(expected));
        let run = call(
            "terminal_run",
            &json!({"command": "ls", "terminal": 2, "wait": 900}),
        );
        let Ok(TerminalCall::Run { terminal, wait, .. }) = run else {
            panic!("not a run");
        };
        assert_eq!((terminal, wait), (Some(2), MAX_WAIT));
        let empty = call("terminal_run", &json!({"command": "  "})).unwrap_err();
        assert!(empty.contains("`command`"), "{empty}");
    }

    #[test]
    fn sending_needs_something_to_send() {
        let stop = call("terminal_send", &json!({"terminal": 1, "keys": ["ctrl+c"]}));
        let expected = TerminalCall::Send {
            terminal: 1,
            text: None,
            keys: vec!["ctrl+c".into()],
        };
        assert_eq!(stop, Ok(expected));
        let nothing = call("terminal_send", &json!({"terminal": 1})).unwrap_err();
        assert!(nothing.contains("`keys`"), "{nothing}");
        let wrong = call("terminal_read", &json!({"terminal": "one"})).unwrap_err();
        assert!(wrong.contains("`terminal`"), "{wrong}");
        assert!(parse("browser_click", &json!({})).is_none());
    }
}
