//! Stored threads, read through the app-server, which owns their files and
//! its index of them: the history list and a reopened chat's messages.

use std::{path::Path, time::Duration};

use serde_json::json;
use vortex_agent::{
    AgentEvent, BlockKey, Compaction, FoundSession, Message, PastMessage, PastSession, TurnOutcome,
};

use crate::{
    client::Client,
    items, notifications,
    protocol::{
        Thread, ThreadItem, ThreadListResponse, ThreadReadResponse, Turn, TurnStatus, UserInput,
    },
    report,
    translate::Translator,
};

/// Threads asked for at once, the most the app-server gives.
const PAGE: u64 = 100;
/// Threads listed at most, the recent ones: each page takes a moment.
const LISTED: usize = 1000;

pub async fn list(program: &Path, cwd: &Path) -> anyhow::Result<Vec<PastSession>> {
    let mut client = Client::start(program, Vec::new(), None).await?;
    let mut sessions = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let params = json!({ "cwd": cwd.to_string_lossy(), "limit": PAGE, "cursor": cursor });
        let listed: ThreadListResponse =
            serde_json::from_value(client.request("thread/list", params).await?)?;
        sessions.extend(listed.data.iter().map(session));
        cursor = listed.next_cursor.filter(|_| !listed.data.is_empty());
        if cursor.is_none() || sessions.len() >= LISTED {
            return Ok(sessions);
        }
    }
}

/// The threads of `cwd` in which `words` were said, with where.
pub async fn search(program: &Path, cwd: &Path, words: &str) -> anyhow::Result<Vec<FoundSession>> {
    let mut client = Client::start(program, Vec::new(), None).await?;
    // It searches every folder's, so its first page may hold others' only.
    let params = json!({ "searchTerm": words, "limit": PAGE });
    let found = client.request("thread/search", params).await?;
    let found = found["data"].as_array().into_iter().flatten();
    Ok(found
        .filter(|found| found["thread"]["cwd"].as_str().map(Path::new) == Some(cwd))
        .filter_map(|found| {
            Some(FoundSession {
                id: found["thread"]["id"].as_str()?.to_owned(),
                snippet: one_line(found["snippet"].as_str()?),
            })
        })
        .collect())
}

/// Deletes a thread for good.
pub async fn delete(program: &Path, thread_id: &str) -> anyhow::Result<()> {
    let mut client = Client::start(program, Vec::new(), None).await?;
    let params = json!({ "threadId": thread_id });
    client.request("thread/delete", params).await.map(drop)
}

fn session(thread: &Thread) -> PastSession {
    let title = thread.name.clone().filter(|name| !name.is_empty());
    PastSession {
        id: thread.id.clone(),
        // The preview is the first message as it was typed; a name is one line.
        title: title.unwrap_or_else(|| one_line(&thread.preview)),
        updated_at: report::at(thread.updated_at),
        open_elsewhere: false,
        agent: "codex",
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub async fn read(program: &Path, thread_id: &str) -> anyhow::Result<Vec<PastMessage>> {
    let mut client = Client::start(program, Vec::new(), None).await?;
    let params = json!({ "threadId": thread_id, "includeTurns": true });
    let read: ThreadReadResponse =
        serde_json::from_value(client.request("thread/read", params).await?)?;
    // Remembers the subagents from one turn to the next.
    let mut translator = Translator::default();
    let turns = read.thread.turns.iter();
    Ok(turns
        .flat_map(|turn| turn_messages(turn, &mut translator))
        .collect())
}

/// A stored turn told as a live one would have shown it.
fn turn_messages(turn: &Turn, translator: &mut Translator) -> Vec<PastMessage> {
    let mut messages: Vec<PastMessage> = (turn.items.iter())
        .flat_map(|item| item_messages(item, translator))
        .collect();
    // A stored turn says when it started, which is when its message was
    // sent; a message that joined it while it ran is not told apart.
    let started = turn.started_at.map(report::at);
    for message in &mut messages {
        if let PastMessage::User(message) = message {
            message.sent_at = started;
        }
    }
    if let Some(took) = turn.duration_ms.and_then(|ms| u64::try_from(ms).ok()) {
        messages.push(PastMessage::Agent(AgentEvent::TurnTook {
            duration: Duration::from_millis(took),
            ended_at: turn.completed_at.map(report::at),
        }));
    }
    let ended = match turn.status {
        TurnStatus::Failed => TurnOutcome::Failed(notifications::why_failed(turn.error.as_ref())),
        TurnStatus::Interrupted => TurnOutcome::Interrupted,
        _ => return messages,
    };
    messages.push(PastMessage::Agent(AgentEvent::TurnEnded(ended)));
    messages
}

fn item_messages(item: &ThreadItem, translator: &mut Translator) -> Vec<PastMessage> {
    let block = |id: &str| BlockKey {
        message_id: id.to_owned(),
        index: 0,
    };
    let agent = |event| vec![PastMessage::Agent(event)];
    match item {
        ThreadItem::UserMessage(message) => vec![PastMessage::User(user_message(&message.content))],
        ThreadItem::AgentMessage(message) => agent(AgentEvent::TextDelta {
            block: block(&message.id),
            text: message.text.clone(),
        }),
        ThreadItem::Reasoning(thought) => {
            let summary = thought.summary.as_deref().unwrap_or_default().join("\n\n");
            if summary.is_empty() {
                return Vec::new();
            }
            agent(AgentEvent::ThinkingDelta {
                block: block(&thought.id),
                text: summary,
            })
        }
        // Neither says when, so how long a subagent took goes unsaid.
        ThreadItem::SubAgentActivity(activity) => {
            let begun = translator.subagent_begins(activity, 0);
            let ended = translator.subagent_activity(activity, 0);
            begun
                .into_iter()
                .chain(ended)
                .map(PastMessage::Agent)
                .collect()
        }
        ThreadItem::ContextCompaction(_) => agent(AgentEvent::Compacted(Compaction {
            automatic: false,
            before: 0,
            after: None,
        })),
        ThreadItem::Plan(plan) => translator
            .plan_written(&plan.id, &plan.text)
            .into_iter()
            .map(PastMessage::Agent)
            .collect(),
        _ => (items::started(item).into_iter())
            .chain(items::completed(item))
            .map(PastMessage::Agent)
            .collect(),
    }
}

fn user_message(content: &[UserInput]) -> Message {
    let mut message = Message::default();
    for input in content {
        match input {
            UserInput::Text(text) => message.text.push_str(&text.text),
            UserInput::Image(image) => {
                let picture = image.url.as_deref().and_then(items::picture_in);
                message.pictures.extend(picture);
            }
            UserInput::LocalImage(image) => message.files.push(image.path.clone().into()),
            UserInput::Mention(mention) => message.files.push(mention.path.clone().into()),
            _ => {}
        }
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_named_by_its_preview_is_named_on_one_line() {
        assert_eq!(
            one_line("- Commit in steps.\n- Look at what is left.\n"),
            "- Commit in steps. - Look at what is left."
        );
    }

    #[test]
    fn a_stored_message_is_sent_when_its_turn_started() {
        let turn: Turn = serde_json::from_value(json!({
            "id": "turn-1",
            "status": "completed",
            "startedAt": 1_795_701_244,
            "items": [{
                "type": "userMessage",
                "id": "item-1",
                "content": [{"type": "text", "text": "hi", "text_elements": []}],
            }],
        }))
        .unwrap();
        let messages = turn_messages(&turn, &mut Translator::default());
        let [PastMessage::User(message)] = messages.as_slice() else {
            panic!("one message: {messages:?}");
        };
        assert_eq!(message.text, "hi");
        assert_eq!(message.sent_at, Some(report::at(1_795_701_244)));
    }

    #[test]
    fn a_stored_message_has_its_picture() {
        const STORED: &str = include_str!("../tests/fixtures/refused.jsonl");
        let read = STORED.lines().last().unwrap();
        let read: serde_json::Value = serde_json::from_str(read).unwrap();
        let read: ThreadReadResponse =
            serde_json::from_value(read["msg"]["result"].clone()).unwrap();
        let mut translator = Translator::default();
        let turns = read.thread.turns.iter();
        let sent: Vec<Message> = turns
            .flat_map(|turn| turn_messages(turn, &mut translator))
            .filter_map(|message| match message {
                PastMessage::User(message) => Some(message),
                PastMessage::Agent(_) => None,
            })
            .collect();
        let asked = sent.iter().find(|it| it.text == "Which colour is this?");
        let pictures = &asked.unwrap().pictures;
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0].media_type, "image/png");
        assert!(pictures[0].data.starts_with(b"\x89PNG"));
    }

    #[test]
    fn a_stored_turn_that_failed_says_why() {
        let turn: Turn = serde_json::from_value(json!({
            "id": "turn-1",
            "status": "failed",
            "error": { "message": "The usage limit was reached." },
            "items": [{ "type": "contextCompaction", "id": "item-1" }],
        }))
        .unwrap();
        let messages = turn_messages(&turn, &mut Translator::default());
        let [
            PastMessage::Agent(AgentEvent::Compacted(_)),
            PastMessage::Agent(AgentEvent::TurnEnded(TurnOutcome::Failed(why))),
        ] = messages.as_slice()
        else {
            panic!("{messages:?}");
        };
        assert_eq!(why, "The usage limit was reached.");
    }
}
