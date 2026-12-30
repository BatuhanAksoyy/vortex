//! A stored conversation's lines as the messages a reopened chat shows.
//!
//! The lines form a tree: each names its parent, and editing an earlier
//! message starts a new branch in the same file. The conversation is the
//! branch that ends at the last message, walked back to its start.

use std::{
    collections::{HashMap, HashSet},
    time::SystemTime,
};

use serde::Deserialize;
use serde_json::Value;
use vortex_agent::{AgentEvent, BlockKey, Message, PastMessage, Picture, ToolCall};

use super::{parallel, typed::typed};
use crate::{
    picture,
    wire::{ImageSource, ToolOutput, ToolUseResult},
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Stored {
    #[serde(rename_all = "camelCase")]
    User {
        #[serde(default)]
        is_meta: bool,
        #[serde(default)]
        is_compact_summary: bool,
        message: UserMessage,
        #[serde(default)]
        tool_use_result: Option<ToolUseResult>,
    },
    #[serde(rename_all = "camelCase")]
    Assistant {
        uuid: String,
        /// Where the block stood in the model's message, as streamed.
        api_block_index: Option<u64>,
        message: AssistantMessage,
    },
    Attachment {
        attachment: Attachment,
    },
    System(super::notes::Note),
    #[serde(other)]
    Other,
}

/// A note the CLI adds to the conversation. What reached the model while a
/// turn ran is stored as a queued command: a message of the user's, or a
/// subagent's report.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Attachment {
    #[serde(rename_all = "camelCase")]
    QueuedCommand {
        prompt: UserContent,
        /// `prompt` for a message; older versions wrote none.
        command_mode: Option<String>,
        #[serde(default)]
        is_meta: bool,
    },
    #[serde(other)]
    Other,
}

impl Attachment {
    /// The message of the user's, or the report, that it holds.
    fn said(self) -> Option<UserContent> {
        let Self::QueuedCommand {
            prompt,
            command_mode,
            is_meta: false,
        } = self
        else {
            return None;
        };
        let is_message = command_mode.is_none_or(|mode| mode == "prompt");
        (is_message || prompt.is_report()).then_some(prompt)
    }
}

#[derive(Deserialize)]
struct UserMessage {
    content: UserContent,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum UserContent {
    Text(String),
    Blocks(Vec<UserBlock>),
}

impl UserContent {
    fn is_report(&self) -> bool {
        matches!(self, Self::Text(text) if text.starts_with("<task-notification>"))
    }

    /// The first text in it.
    fn text(self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text),
            Self::Blocks(blocks) => blocks.into_iter().find_map(|block| match block {
                UserBlock::Text { text } => Some(text),
                _ => None,
            }),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum UserBlock {
    Text {
        text: String,
    },
    Image {
        source: ImageSource,
    },
    ToolResult {
        tool_use_id: String,
        #[serde(default)]
        content: ToolOutput,
        #[serde(default)]
        is_error: bool,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct AssistantMessage {
    /// The model's message id, which the streamed blocks carry too.
    id: Option<String>,
    content: Vec<AssistantBlock>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AssistantBlock {
    Text {
        text: String,
    },
    Thinking {
        thinking: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    #[serde(other)]
    Other,
}

pub fn messages(text: &str) -> Vec<PastMessage> {
    let lines: Vec<Value> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let chain = conversation(&lines);
    let before = std::iter::once(None).chain(chain.iter().copied().map(Some));
    before
        .zip(&chain)
        .flat_map(|(before, &line)| match Stored::deserialize(line) {
            Ok(Stored::System(note)) => note.shown(before).into_iter().collect(),
            Ok(stored) => stamped(shown(stored), line),
            Err(_) => Vec::new(),
        })
        .collect()
}

/// The text a user line shows in a list: `None` for a line the user did
/// not type (tool results, the CLI's own notes, a compaction summary).
pub fn user_prompt(line: &Value) -> Option<String> {
    match typed(&sent(line)?.text()?)? {
        PastMessage::User(message) => Some(message.text),
        PastMessage::Agent(_) => None,
    }
}

/// Whether a line is a message of the user's that has a picture.
pub fn has_picture(line: &Value) -> bool {
    let is_picture = |block: &UserBlock| matches!(block, UserBlock::Image { .. });
    matches!(sent(line), Some(UserContent::Blocks(blocks)) if blocks.iter().any(is_picture))
}

/// What a user line holds, or one that reached the model during a turn;
/// `None` for the CLI's own.
fn sent(line: &Value) -> Option<UserContent> {
    match Stored::deserialize(line).ok()? {
        Stored::User {
            is_meta: false,
            is_compact_summary: false,
            message,
            ..
        } => Some(message.content),
        Stored::Attachment { attachment } => attachment.said(),
        _ => None,
    }
}

/// What the user or the agent said in a stored line, if anything.
pub fn said(line: &Value) -> Option<String> {
    if let Some(prompt) = user_prompt(line) {
        return Some(prompt);
    }
    let Ok(Stored::Assistant { message, .. }) = Stored::deserialize(line) else {
        return None;
    };
    let texts = message.content.into_iter().filter_map(|block| match block {
        AssistantBlock::Text { text } => Some(text),
        _ => None,
    });
    let texts: Vec<String> = texts.collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}

/// The branch ending at the last message, oldest first. A compaction starts
/// a new chain whose first line still names the one before it.
fn conversation(lines: &[Value]) -> Vec<&Value> {
    let by_id: HashMap<&str, usize> = (0..)
        .zip(lines)
        .filter_map(|(at, line)| Some((field(line, "uuid")?, at)))
        .collect();
    let mut next = lines.iter().rposition(ends_chain);
    let mut seen = HashSet::new();
    let mut chain = Vec::new();
    while let Some(at) = next.filter(|at| seen.insert(*at)) {
        chain.push(at);
        let line = &lines[at];
        let parent = field(line, "parentUuid").or_else(|| field(line, "logicalParentUuid"));
        next = parent.and_then(|parent| by_id.get(parent).copied());
    }
    let places = parallel::with_them(lines, &chain);
    places.into_iter().map(|at| &lines[at]).collect()
}

/// A message, one that reached the model during a turn, or a note the CLI
/// adds after the last one.
fn ends_chain(line: &Value) -> bool {
    let is_queued = || line.pointer("/attachment/type") == Some(&Value::from("queued_command"));
    is_main_message(line) || is_queued() || super::notes::is_note(line)
}

fn is_main_message(line: &Value) -> bool {
    matches!(field(line, "type"), Some("user" | "assistant"))
        && line.get("isSidechain") != Some(&Value::Bool(true))
}

pub(super) fn field<'a>(line: &'a Value, key: &str) -> Option<&'a str> {
    line.get(key)?.as_str()
}

/// The messages on `line` with the time the line was written: the user's
/// carry it, and what the agent wrote and did is told it.
fn stamped(mut messages: Vec<PastMessage>, line: &Value) -> Vec<PastMessage> {
    let at = field(line, "timestamp")
        .and_then(|stamp| stamp.parse::<jiff::Timestamp>().ok())
        .map(SystemTime::from);
    for message in &mut messages {
        if let PastMessage::User(message) = message {
            message.sent_at = at;
        }
    }
    let Some(at) = at else {
        return messages;
    };
    // What the agent wrote and did is each told when.
    messages
        .into_iter()
        .flat_map(|message| match message {
            PastMessage::Agent(
                AgentEvent::TextDelta { .. }
                | AgentEvent::ThinkingDelta { .. }
                | AgentEvent::ToolCall(_)
                | AgentEvent::ToolResult { .. },
            ) => {
                vec![PastMessage::Agent(AgentEvent::Stamp(at)), message]
            }
            other => vec![other],
        })
        .collect()
}

fn shown(line: Stored) -> Vec<PastMessage> {
    match line {
        Stored::User {
            is_meta: false,
            is_compact_summary: false,
            message,
            tool_use_result,
        } => user_messages(message.content, tool_use_result),
        Stored::Assistant {
            uuid,
            api_block_index,
            message,
        } => assistant_messages(&uuid, api_block_index, message),
        Stored::Attachment { attachment } => {
            (attachment.said()).map_or_else(Vec::new, |content| user_messages(content, None))
        }
        Stored::User { .. } | Stored::System(_) | Stored::Other => Vec::new(),
    }
}

fn user_messages(content: UserContent, result: Option<ToolUseResult>) -> Vec<PastMessage> {
    let blocks = match content {
        UserContent::Text(text) => return typed(&text).into_iter().collect(),
        UserContent::Blocks(blocks) => blocks,
    };
    let mut pictures: Vec<Picture> = Vec::new();
    let mut messages: Vec<PastMessage> = Vec::new();
    let mut patch = ToolUseResult::patch(result);
    for block in blocks {
        match block {
            UserBlock::Text { text } => messages.extend(typed(&text)),
            UserBlock::Image { source } => pictures.extend(picture::decode(&source)),
            UserBlock::ToolResult {
                tool_use_id,
                content,
                is_error,
            } => {
                let (output, pictures) = content.into_parts();
                messages.push(PastMessage::Agent(AgentEvent::ToolResult {
                    id: tool_use_id,
                    output,
                    pictures,
                    is_error,
                    patch: std::mem::take(&mut patch),
                }));
            }
            UserBlock::Other => {}
        }
    }
    attach(&mut messages, pictures);
    messages
}

/// Pictures sent with a message belong to its text; sent alone, they are
/// a message of their own.
fn attach(messages: &mut Vec<PastMessage>, pictures: Vec<Picture>) {
    if pictures.is_empty() {
        return;
    }
    match messages.iter_mut().find_map(|message| match message {
        PastMessage::User(message) => Some(message),
        PastMessage::Agent(_) => None,
    }) {
        Some(message) => message.pictures = pictures,
        None => messages.push(PastMessage::User(Message {
            pictures,
            ..Message::default()
        })),
    }
}

/// Each block keyed as it was when streamed: by the model's message and
/// the block's place in it, so what Vortex kept of a block finds it again.
/// Older lines without both are keyed by the line.
fn assistant_messages(
    uuid: &str,
    api_block_index: Option<u64>,
    message: AssistantMessage,
) -> Vec<PastMessage> {
    let streamed = message.id.zip(api_block_index);
    (0..)
        .zip(message.content)
        .filter_map(|(index, block)| {
            let block_key = || match &streamed {
                Some((id, at)) => BlockKey {
                    message_id: id.clone(),
                    index: at + index,
                },
                None => BlockKey {
                    message_id: uuid.to_owned(),
                    index,
                },
            };
            let event = match block {
                AssistantBlock::Text { text } if !text.trim().is_empty() => AgentEvent::TextDelta {
                    block: block_key(),
                    text,
                },
                // The CLI stores no thinking text unless asked to show it.
                AssistantBlock::Thinking { thinking } if !thinking.is_empty() => {
                    AgentEvent::ThinkingDelta {
                        block: block_key(),
                        text: thinking,
                    }
                }
                AssistantBlock::ToolUse { id, name, input } => AgentEvent::ToolCall(ToolCall {
                    id,
                    parent: None,
                    name,
                    input,
                }),
                _ => return None,
            };
            Some(PastMessage::Agent(event))
        })
        .collect()
}
