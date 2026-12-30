//! A thread item's start and end, as tool calls and their results.
//!
//! Commands show as `Bash` calls and file changes as `Edit` / `Write` calls,
//! the names the chat already draws cards for, with the input those cards
//! read (`command`, `file_path`).

mod drawing;

use std::{io::Read as _, path::Path};

use serde_json::{Value, json};
use vortex_agent::{AgentEvent, ToolCall};

use crate::{
    patch,
    protocol::{
        CommandExecutionStatus, FileUpdateChange, PatchApplyStatus, PatchChangeKind, ThreadItem,
        ThreadItemCommandExecution, ThreadItemFileChange, ThreadItemMcpToolCall,
        ThreadItemWebSearch, WebSearchAction,
    },
};

/// The calls an item starts; empty for an item that is no tool call.
pub fn started(item: &ThreadItem) -> Vec<AgentEvent> {
    let call = |id: &str, name: &str, input: Value| {
        AgentEvent::ToolCall(ToolCall {
            id: id.to_owned(),
            parent: None,
            name: name.to_owned(),
            input,
        })
    };
    match item {
        ThreadItem::CommandExecution(run) => {
            vec![call(&run.id, "Bash", json!({ "command": command(run) }))]
        }
        ThreadItem::FileChange(change) => (change.changes.iter().enumerate())
            .map(|(index, file)| {
                let change_of_file = file_change(file);
                call(
                    &change_id(change, index),
                    change_of_file.tool,
                    change_of_file.input,
                )
            })
            .collect(),
        ThreadItem::McpToolCall(tool) => {
            let name = format!("mcp__{}__{}", tool.server, tool.tool);
            vec![call(&tool.id, &name, tool.arguments.clone())]
        }
        ThreadItem::WebSearch(search) => {
            vec![call(&search.id, "WebSearch", searched_for(search))]
        }
        ThreadItem::ImageView(view) => {
            vec![call(&view.id, "Read", json!({ "file_path": view.path }))]
        }
        ThreadItem::ImageGeneration(drawing) => {
            vec![call(&drawing.id, drawing::TOOL, json!({}))]
        }
        _ => Vec::new(),
    }
}

/// The results an item ends with; empty for an item that is no tool call.
pub fn completed(item: &ThreadItem) -> Vec<AgentEvent> {
    match item {
        ThreadItem::CommandExecution(run) => vec![command_result(run)],
        ThreadItem::FileChange(change) => file_results(change),
        ThreadItem::McpToolCall(tool) => vec![tool_result(tool)],
        // Codex learns what was searched for only as the search ends.
        ThreadItem::WebSearch(search) => vec![
            AgentEvent::ToolInput {
                id: search.id.clone(),
                input: searched_for(search),
            },
            result(&search.id, String::new(), false),
        ],
        ThreadItem::ImageGeneration(drawing) => vec![
            AgentEvent::ToolInput {
                id: drawing.id.clone(),
                input: drawing::input(drawing),
            },
            drawing::result(drawing),
        ],
        ThreadItem::ImageView(view) => vec![view_result(&view.id, Path::new(&view.path))],
        _ => Vec::new(),
    }
}

/// What the model looked for on the web, or the page it opened there.
fn searched_for(search: &ThreadItemWebSearch) -> Value {
    let opened = match &search.action {
        Some(WebSearchAction::OpenPage(page)) => page.url.as_ref(),
        Some(WebSearchAction::FindInPage(find)) => find.url.as_ref(),
        _ => None,
    };
    match opened {
        Some(url) => json!({ "url": url }),
        None => json!({ "query": search.query }),
    }
}

/// How a patch changes one file, as the call of a tool that does just that.
#[derive(Clone, Debug, PartialEq)]
pub struct FileChange {
    pub tool: &'static str,
    pub path: String,
    pub input: Value,
}

pub fn file_change(file: &FileUpdateChange) -> FileChange {
    let path = &file.path;
    let (tool, input) = match &file.kind {
        // Codex gives an added or deleted file's text where a change's diff
        // would be.
        PatchChangeKind::Add => (
            "Write",
            json!({ "file_path": path, "content": file.diff, "new_file": true }),
        ),
        PatchChangeKind::Delete => ("Delete", json!({ "file_path": path, "content": file.diff })),
        PatchChangeKind::Update(update) => (
            "Edit",
            json!({ "file_path": path, "patch": file.diff, "moved_to": update.move_path }),
        ),
        PatchChangeKind::Unrecognized => ("Edit", json!({ "file_path": path, "patch": file.diff })),
    };
    FileChange {
        tool,
        path: path.clone(),
        input,
    }
}

/// The command the model wrote, without the login shell Codex wraps it in.
pub fn command(run: &ThreadItemCommandExecution) -> String {
    match run.command_actions.as_slice() {
        [only] => action_command(only).unwrap_or(&run.command).to_owned(),
        _ => run.command.clone(),
    }
}

pub(crate) fn action_command(action: &crate::protocol::CommandAction) -> Option<&str> {
    use crate::protocol::CommandAction as Action;
    Some(match action {
        Action::Read(read) => &read.command,
        Action::ListFiles(list) => &list.command,
        Action::Search(search) => &search.command,
        Action::Unknown(unknown) => &unknown.command,
        Action::Unrecognized => return None,
    })
}

/// One call per file: the item's own id for its first file.
pub fn change_id(change: &ThreadItemFileChange, index: usize) -> String {
    if index == 0 {
        change.id.clone()
    } else {
        format!("{}#{index}", change.id)
    }
}

fn result(id: &str, output: String, is_error: bool) -> AgentEvent {
    AgentEvent::ToolResult {
        id: id.to_owned(),
        output,
        pictures: Vec::new(),
        is_error,
        patch: Vec::new(),
    }
}

fn command_result(run: &ThreadItemCommandExecution) -> AgentEvent {
    let output = run.aggregated_output.clone().unwrap_or_default();
    match run.status {
        CommandExecutionStatus::Declined => {
            result(&run.id, "The command was declined.".to_owned(), true)
        }
        CommandExecutionStatus::Failed => result(&run.id, output, true),
        _ => result(&run.id, output, run.exit_code.is_some_and(|code| code != 0)),
    }
}

fn file_results(change: &ThreadItemFileChange) -> Vec<AgentEvent> {
    let failed = !matches!(change.status, PatchApplyStatus::Completed);
    let output = match change.status {
        PatchApplyStatus::Declined => "The change was declined.",
        PatchApplyStatus::Failed => "The change could not be applied.",
        _ => "",
    };
    (change.changes.iter().enumerate())
        .map(|(index, file)| AgentEvent::ToolResult {
            id: change_id(change, index),
            output: output.to_owned(),
            pictures: Vec::new(),
            is_error: failed,
            patch: file_patch(file),
        })
        .collect()
}

/// An added or deleted file's text shows in the row already; only a change
/// gets hunks.
fn file_patch(file: &FileUpdateChange) -> Vec<vortex_agent::Hunk> {
    match file.kind {
        PatchChangeKind::Add | PatchChangeKind::Delete => Vec::new(),
        _ => patch::hunks(&file.diff),
    }
}

/// The largest file read in as a picture, so a huge one is not held in
/// memory for as long as the chat is.
const PICTURE_LIMIT: u64 = 10 * 1024 * 1024;

/// Codex names the file the model looked at, not what was in it, so the
/// picture is read here, as it was when the model saw it.
fn view_result(id: &str, path: &Path) -> AgentEvent {
    let picture = file_picture(path);
    AgentEvent::ToolResult {
        id: id.to_owned(),
        output: match picture {
            Some(_) => String::new(),
            None => "The picture could not be read.".to_owned(),
        },
        pictures: picture.into_iter().collect(),
        is_error: false,
        patch: Vec::new(),
    }
}

fn file_picture(path: &Path) -> Option<vortex_agent::Picture> {
    let mut data = Vec::new();
    // Only a plain file: reading a pipe or a device could never end.
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    std::fs::File::open(path)
        .ok()?
        .take(PICTURE_LIMIT + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() as u64 > PICTURE_LIMIT {
        return None;
    }
    Some(vortex_agent::Picture {
        media_type: media_type(&data)?.to_owned(),
        data: data.into(),
    })
}

/// The type by the file's first bytes, whatever its name says; `None` for
/// what is not a picture the chat draws.
fn media_type(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

/// An MCP result's text, and its pictures, such as a browser screenshot.
fn tool_result(tool: &ThreadItemMcpToolCall) -> AgentEvent {
    if let Some(error) = &tool.error {
        return result(&tool.id, error.message.clone(), true);
    }
    let blocks: Vec<&Value> = (tool.result.iter())
        .flat_map(|result| &result.content)
        .collect();
    let texts = (blocks.iter()).filter_map(|block| block.get("text").and_then(Value::as_str));
    AgentEvent::ToolResult {
        id: tool.id.clone(),
        output: texts.collect::<Vec<_>>().join("\n"),
        pictures: blocks.iter().filter_map(|block| picture(block)).collect(),
        is_error: false,
        patch: Vec::new(),
    }
}

/// The picture a `data:` address holds, as Vortex sends one; `None` for any
/// other address.
pub fn picture_in(url: &str) -> Option<vortex_agent::Picture> {
    use base64::Engine as _;
    let (media_type, data) = url.strip_prefix("data:")?.split_once(";base64,")?;
    let data = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    Some(vortex_agent::Picture {
        media_type: media_type.to_owned(),
        data: data.into(),
    })
}

/// An MCP image block's picture; `None` for another block or bad base64.
fn picture(block: &Value) -> Option<vortex_agent::Picture> {
    use base64::Engine as _;
    if block.get("type")? != "image" {
        return None;
    }
    let data = base64::engine::general_purpose::STANDARD
        .decode(block.get("data")?.as_str()?)
        .ok()?;
    Some(vortex_agent::Picture {
        media_type: block.get("mimeType")?.as_str()?.to_owned(),
        data: data.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_viewed_file_is_a_picture_only_when_it_holds_one() {
        let dir = tempfile::tempdir().unwrap();
        let picture = dir.path().join("shot.dat");
        std::fs::write(&picture, b"\x89PNG\r\n\x1a\nrest").unwrap();
        let other = dir.path().join("note.png");
        std::fs::write(&other, "not a picture").unwrap();
        assert_eq!(file_picture(&picture).unwrap().media_type, "image/png");
        assert_eq!(file_picture(&other), None);
        assert_eq!(file_picture(dir.path()), None);
        assert_eq!(file_picture(&dir.path().join("gone.png")), None);
    }
}
