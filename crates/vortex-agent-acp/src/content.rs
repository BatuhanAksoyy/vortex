//! Vortex's messages as ACP content blocks, and the agent's blocks as text and
//! pictures.

use std::path::PathBuf;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use vortex_agent::{Message, Picture};

/// `message` as the prompt's blocks: its text, its pictures as images and
/// its files as links the agent reads itself.
#[must_use]
pub fn prompt(message: &Message) -> Vec<Value> {
    let mut blocks = vec![json!({ "type": "text", "text": message.text })];
    for picture in &message.pictures {
        let data = STANDARD.encode(&picture.data);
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

/// What a finished call gave: its words, as the tool Vortex calls `tool`
/// would say them, and the pictures among them.
#[must_use]
pub fn result(tool: &str, update: &Value) -> (String, Vec<Picture>) {
    let blocks = || {
        array(&update["content"])
            .iter()
            .map(|block| &block["content"])
    };
    let pictures: Vec<Picture> = blocks().filter_map(picture).collect();
    let texts = blocks().filter_map(|content| content["text"].as_str());
    // A picture's own words only name its file, which the row does already.
    let mut text = if pictures.is_empty() {
        texts.collect::<Vec<_>>().join("\n")
    } else {
        String::new()
    };
    match tool {
        "Read" => without_heading(&mut text),
        "Bash" => text = printed(&text),
        _ => {}
    }
    (text, pictures)
}

/// A file's lines without the one that says which they are.
fn without_heading(text: &mut String) {
    let told = |line: &str| line.starts_with("Read file ") || line.starts_with("Showing lines ");
    if let Some((_, rest)) = text.split_once('\n').filter(|(line, _)| told(line)) {
        *text = rest
            .trim_end_matches("\n(no newline at end of file)")
            .to_owned();
    }
}

/// What a command printed, without the agent's words that it went well; how
/// one that did not ended stays.
fn printed(text: &str) -> String {
    if text == "(no output, exit code 0)" {
        return String::new();
    }
    let ended = text.split_once("\n\nCommand output:\n");
    match ended.filter(|(line, _)| line.starts_with("Command exited with code ")) {
        Some(("Command exited with code 0.", output)) => output.to_owned(),
        Some((line, output)) => format!("{output}\n{line}"),
        None => text.to_owned(),
    }
}

/// The picture an image block holds.
#[must_use]
pub fn picture(content: &Value) -> Option<Picture> {
    if content["type"] != "image" {
        return None;
    }
    let data = STANDARD.decode(content["data"].as_str()?).ok()?;
    Some(Picture {
        media_type: content["mimeType"].as_str()?.to_owned(),
        data: data.into(),
    })
}

/// The file a link names, when it is one on this computer.
#[must_use]
pub fn linked_file(content: &Value) -> Option<PathBuf> {
    let path = content["uri"].as_str()?.strip_prefix("file://")?;
    let path = percent_decode_str(path).decode_utf8().ok()?;
    // `/C:/a.txt`, as a URL has it.
    let windows = path.strip_prefix('/').filter(|_| cfg!(windows));
    (content["type"] == "resource_link").then(|| PathBuf::from(windows.unwrap_or(&path)))
}

#[must_use]
pub fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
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

    use super::{prompt, result};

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
    fn a_result_is_told_without_the_agents_words_around_it() {
        let said = |tool: &str, text: &str| {
            let content =
                json!([{ "type": "content", "content": { "type": "text", "text": text } }]);
            result(tool, &json!({ "content": content })).0
        };
        assert_eq!(
            said("Read", "Read file a.js, lines 1-2\n1: a\n2: b"),
            "1: a\n2: b"
        );
        let short = "Showing lines 1-1 of 1\n1: a\n(no newline at end of file)";
        assert_eq!(said("Read", short), "1: a");
        assert_eq!(said("Read", "Image"), "Image");
        let fine = "Command exited with code 0.\n\nCommand output:\nvortex\n";
        assert_eq!(said("Bash", fine), "vortex\n");
        let failed = "Command exited with code 2.\n\nCommand output:\nno\n";
        assert_eq!(said("Bash", failed), "no\n\nCommand exited with code 2.");
        assert_eq!(said("Bash", "(no output, exit code 0)"), "");
    }
}
