//! What a permission card asks, worded by tool, and what its lasting answers
//! would allow.

use std::path::Path;

use serde_json::Value;
use vortex_agent::PermissionRequest;

use crate::{
    edit_diff::EditDiff,
    tool_format::{self, plural},
};

/// The question and the argument it is about.
pub(crate) fn describe(request: &PermissionRequest, root: &Path, agent: &str) -> (String, String) {
    let input = &request.input;
    if let Some(changes) = changes(input) {
        return (several(&changes), String::new());
    }
    if let Some(described) = terminal(request).or_else(|| session(request, agent)) {
        return described;
    }
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    match (request.tool.as_str(), tool_format::file_name(input)) {
        (tool @ ("Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "Delete"), Some(file)) => {
            (change(tool, input, file), String::new())
        }
        ("Bash", _) => {
            let command = text("command").map(str::to_owned);
            (
                format!("Allow {agent} to run this command?"),
                command.unwrap_or_else(|| tool_format::detail(input, root)),
            )
        }
        ("ExitPlanMode", _) => (
            "The plan is ready. Start implementing?".to_owned(),
            text("plan").unwrap_or_default().to_owned(),
        ),
        ("Script", _) => (
            format!("Allow {agent} to run this script?"),
            text("code").unwrap_or_default().to_owned(),
        ),
        ("RequestAccess", _) => access(input, root, agent),
        (tool, _) => (
            format!("Allow {agent} to use {}?", tool_format::title(tool)),
            given(tool, input, root),
        ),
    }
}

/// What a tool is given: all of it for one of a connected app, whose effect
/// nothing else on the card tells.
fn given(tool: &str, input: &Value, root: &Path) -> String {
    if tool_format::mcp_name(tool).is_some() {
        tool_format::arguments(input)
    } else {
        tool_format::detail(input, root)
    }
}

/// The changes of a request that makes several at once.
pub(super) fn changes(input: &Value) -> Option<Vec<&Value>> {
    let changes: Vec<&Value> = input.get("changes")?.as_array()?.iter().collect();
    (!changes.is_empty()).then_some(changes)
}

fn several(changes: &[&Value]) -> String {
    if let [only] = changes {
        let file = tool_format::file_name(only).unwrap_or_default();
        return change(tool(only), only, file);
    }
    let count = changes.len();
    if changes.iter().all(|change| tool(change) == "Delete") {
        return format!("Delete these {count} files?");
    }
    format!("Make these {}?", plural(count, "change"))
}

fn tool(change: &Value) -> &str {
    change
        .get("tool")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn change(tool: &str, input: &Value, file: &str) -> String {
    let moved_to = input.get("moved_to").and_then(Value::as_str);
    match (tool, moved_to) {
        ("Delete", _) => format!("Delete {file}?"),
        ("Write", _) if creates(input) => format!("Create {file}?"),
        (_, Some(to)) if patch(input).is_empty() => format!("Move {file} to {to}?"),
        (_, Some(to)) => format!("Make this edit to {file} and move it to {to}?"),
        _ => format!("Make this edit to {file}?"),
    }
}

fn creates(input: &Value) -> bool {
    input.get("new_file") == Some(&Value::Bool(true))
}

fn patch(input: &Value) -> &str {
    input
        .get("patch")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// One of several changes: `Delete notes.md`, and the lines it changes.
pub(super) fn listed(change: &Value, root: &Path) -> (String, EditDiff) {
    let tool = tool(change);
    let file = tool_format::detail(change, root);
    let moved_to = change.get("moved_to").and_then(Value::as_str);
    let name = match (tool, moved_to) {
        ("Delete", _) => format!("Delete {file}"),
        ("Write", _) if creates(change) => format!("Create {file}"),
        (_, Some(to)) => format!("Edit {file} and move it to {to}"),
        _ => format!("Edit {file}"),
    };
    (name, EditDiff::of(tool, change).unwrap_or_default())
}

/// The lines a request changes, marked and each file's under its name, for
/// where they show as text; `None` for a request that changes no file.
pub(crate) fn change_lines(
    request: &PermissionRequest,
    root: &Path,
    limit: usize,
) -> Option<String> {
    if let Some(changes) = changes(&request.input) {
        let each = limit / changes.len();
        let texts: Vec<String> = changes
            .iter()
            .map(|change| {
                let (name, diff) = listed(change, root);
                let lines = diff.marked(each).unwrap_or_default();
                format!("{name}\n{lines}")
            })
            .collect();
        return Some(texts.join("\n\n"));
    }
    let diff = EditDiff::of(&request.tool, &request.input)?;
    let file = tool_format::detail(&request.input, root);
    Some(match diff.marked(limit) {
        Some(lines) => format!("{file}\n{lines}"),
        None => file,
    })
}

/// More access than the agent has: folders, or the network.
fn access(input: &Value, root: &Path, agent: &str) -> (String, String) {
    let folders = |key: &str| {
        let folders = input.get(key).and_then(Value::as_array);
        let folders = folders.map_or(&[][..], Vec::as_slice).iter();
        folders.filter_map(Value::as_str).collect::<Vec<_>>()
    };
    let (write, read) = (folders("write"), folders("read"));
    let network = input.get("network") == Some(&Value::Bool(true));
    let title = match (write.as_slice(), read.as_slice(), network) {
        ([folder], [], false) => format!("Let {agent} change files in {}?", name(folder)),
        ([], [folder], false) => format!("Let {agent} read {}?", name(folder)),
        ([], [], true) => format!("Let {agent} use the network?"),
        _ => format!("Give {agent} more access?"),
    };
    let line = |what: &str, folder: &str| {
        let outside = if Path::new(folder).starts_with(root) {
            ""
        } else {
            ", outside this project"
        };
        format!("{what} {folder}{outside}")
    };
    let mut lines: Vec<String> = write.iter().map(|it| line("Change files in", it)).collect();
    lines.extend(read.iter().map(|it| line("Read", it)));
    lines.extend(network.then(|| "Use the network".to_owned()));
    (title, lines.join("\n"))
}

fn name(folder: &str) -> &str {
    let name = Path::new(folder).file_name();
    name.and_then(std::ffi::OsStr::to_str).unwrap_or(folder)
}

/// Vortex's terminal tools, which type into a shell the user sees.
/// Starting another agent, which works by itself on the user's limits.
fn session(request: &PermissionRequest, agent: &str) -> Option<(String, String)> {
    let text = |key: &str| request.input.get(key).and_then(Value::as_str);
    let started = request.tool == "mcp__vortex__session_start";
    started.then(|| {
        let place = text("worktree").filter(|name| !name.trim().is_empty());
        let place = place.map_or_else(String::new, |name| format!(" in a new worktree, {name}"));
        (
            format!("Allow {agent} to start another session{place}?"),
            text("message").unwrap_or_default().to_owned(),
        )
    })
}

fn terminal(request: &PermissionRequest) -> Option<(String, String)> {
    let input = &request.input;
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    let terminal = input.get("terminal").and_then(Value::as_u64);
    match request.tool.as_str() {
        "mcp__vortex__terminal_run" => {
            let place = terminal.map_or_else(
                || "a new terminal".to_owned(),
                |number| format!("terminal {number}"),
            );
            let command = text("command").unwrap_or_default().to_owned();
            Some((format!("Run this command in {place}?"), command))
        }
        "mcp__vortex__terminal_send" => {
            let keys: Vec<&str> = input
                .get("keys")
                .and_then(Value::as_array)
                .map_or_default(|keys| keys.iter().filter_map(Value::as_str).collect());
            let typed = text("text").map(str::to_owned);
            let pressed = (!keys.is_empty()).then(|| format!("Keys: {}", keys.join(", ")));
            let detail: Vec<String> = typed.into_iter().chain(pressed).collect();
            let number = terminal.unwrap_or_default();
            Some((
                format!("Type this into terminal {number}?"),
                detail.join("\n"),
            ))
        }
        _ => None,
    }
}

/// What a rule for the command asked about alone lets through.
pub(super) const EXACT: &str = "exactly this command";

/// What `rules`, as the agents write them, let through unasked:
/// `Bash(npm test:*)` is every command that starts with `npm test`.
/// `command` is the one asked about, which is on the card already.
pub(crate) fn allowed(rules: &[String], command: Option<&str>) -> String {
    if let ([rule], Some(command)) = (rules, command)
        && rule
            .strip_prefix("Bash(")
            .and_then(|rule| rule.strip_suffix(')'))
            == Some(command)
    {
        return EXACT.to_owned();
    }
    let allowed: Vec<String> = rules.iter().map(|rule| allows(rule)).collect();
    allowed.join(", and ")
}

/// What one of an agent's rules lets through unasked, in words.
#[must_use]
pub fn allows(rule: &str) -> String {
    let parts = rule.strip_suffix(')').and_then(|rule| rule.split_once('('));
    let Some((tool, what)) = parts else {
        return format!("every use of {}", tool_format::title(rule));
    };
    match (tool, what.strip_suffix(":*")) {
        ("Bash", Some(start)) => format!("every command that starts with `{start}`"),
        ("Bash", None) if what.contains('*') => format!("commands like `{what}`"),
        ("Bash", None) => format!("the command `{what}`"),
        ("WebFetch", _) => {
            let site = what.strip_prefix("domain:").unwrap_or(what);
            format!("reading pages on {site}")
        }
        ("Read", _) => format!("reading {what}"),
        ("Edit" | "Write", _) => format!("changing {what}"),
        _ => format!("{} for {what}", tool_format::title(tool)),
    }
}
