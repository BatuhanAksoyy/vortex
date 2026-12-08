//! Vortex's messages as ACP content blocks, and the agent's tool calls as
//! the ones Vortex draws.

use base64::Engine as _;
use serde_json::{Value, json};
use vortex_agent::{Message, ToolCall};

/// `message` as the prompt's blocks: its text, its pictures as images and
/// its files as links the agent reads itself.
#[must_use]
pub fn prompt(message: &Message) -> Vec<Value> {
    let mut blocks = vec![json!({ "type": "text", "text": message.text })];
    for picture in &message.pictures {
        let data = base64::engine::general_purpose::STANDARD.encode(&picture.data);
        blocks.push(json!({ "type": "image", "mimeType": picture.media_type, "data": data }));
    }
    for file in &message.files {
        let name = file
            .file_name()
            .map_or_else(|| file.to_string_lossy(), |name| name.to_string_lossy());
        let uri = format!("file://{}", file.display());
        blocks.push(json!({ "type": "resource_link", "uri": uri, "name": name }));
    }
    blocks
}

/// The call `update` reports, named as Vortex names such a tool: a shell
/// command is `Bash`, as the chat draws it with its command.
#[must_use]
pub fn tool_call(update: &Value) -> ToolCall {
    let input = update["rawInput"].clone();
    let (name, input) = match update["kind"].as_str() {
        Some("execute") if input.get("command").is_some() => {
            ("Bash".to_owned(), json!({ "command": input["command"] }))
        }
        _ => (tool_name(update), input),
    };
    ToolCall {
        id: update["toolCallId"].as_str().unwrap_or_default().to_owned(),
        parent: None,
        name,
        input,
    }
}

fn tool_name(update: &Value) -> String {
    let named = update["name"].as_str().or_else(|| update["title"].as_str());
    named.unwrap_or("tool").to_owned()
}

/// The text a finished call's content holds.
#[must_use]
pub fn output(update: &Value) -> String {
    let blocks = update["content"].as_array().map_or(&[][..], Vec::as_slice);
    let texts = blocks
        .iter()
        .filter_map(|block| block["content"]["text"].as_str());
    texts.collect::<Vec<_>>().join("\n")
}

/// A message chunk's text.
#[must_use]
pub fn chunk_text(update: &Value) -> Option<&str> {
    update["content"]["text"].as_str()
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use vortex_agent::{Message, Picture};

    use super::{prompt, tool_call};

    #[test]
    fn a_message_is_text_then_pictures_then_files() {
        let message = Message {
            text: "look".into(),
            pictures: vec![Picture {
                media_type: "image/png".into(),
                data: vec![1, 2, 3].into(),
            }],
            files: vec!["/work/a.rs".into()],
            ..Message::default()
        };
        let blocks = prompt(&message);
        assert_eq!(blocks[0], json!({ "type": "text", "text": "look" }));
        assert_eq!(blocks[1]["data"], "AQID");
        assert_eq!(blocks[2]["uri"], "file:///work/a.rs");
        assert_eq!(blocks[2]["name"], "a.rs");
    }

    #[test]
    fn a_shell_call_is_drawn_as_bash() {
        let update = json!({ "toolCallId": "c1", "name": "shell", "kind": "execute",
            "rawInput": { "command": "echo vortex", "cwd": "/work" } });
        let call = tool_call(&update);
        assert_eq!(
            (call.name.as_str(), &call.input),
            ("Bash", &json!({ "command": "echo vortex" }))
        );
        let other = tool_call(
            &json!({ "toolCallId": "c2", "name": "execute", "kind": "other",
            "rawInput": { "code": "x" } }),
        );
        assert_eq!(other.name, "execute");
    }
}
