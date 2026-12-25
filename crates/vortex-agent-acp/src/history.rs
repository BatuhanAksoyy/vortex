use std::{path::Path, time::SystemTime};

use async_process::{Command, Stdio};
use jiff::Timestamp;
use serde_json::{Value, json};
use vortex_agent::{Message, PastMessage, PastSession};
use vortex_sys::NoConsole as _;

use crate::{
    Agent,
    client::Client,
    content,
    subagents::Subagents,
    updates::{self, Calls},
};

pub async fn list(agent: Agent, program: &Path, cwd: &Path) -> anyhow::Result<Vec<PastSession>> {
    let mut client = Client::start(agent, program, cwd).await?;
    let mut sessions = Vec::new();
    let mut cursor = Value::Null;
    loop {
        let mut params = json!({ "cwd": cwd });
        if !cursor.is_null() {
            params["cursor"] = cursor.clone();
        }
        let result = client.request("session/list", params, |_| {}).await?;
        sessions.extend(
            content::array(&result["sessions"])
                .iter()
                .filter_map(|value| session(agent, value)),
        );
        let next = result["nextCursor"].clone();
        if next.is_null() || next == cursor {
            break;
        }
        cursor = next;
    }
    sessions.sort_by_key(|session| std::cmp::Reverse(session.updated_at));
    Ok(sessions)
}

/// Deletes `OpenCode`'s session `id` and those of its subagents.
pub async fn delete(program: &Path, cwd: &Path, id: &str) -> anyhow::Result<()> {
    let mut command = Command::new(program);
    command
        .no_console()
        .args(["session", "delete", id])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let answered = command.output().await?;
    let error = String::from_utf8_lossy(&answered.stderr);
    anyhow::ensure!(answered.status.success(), "{}", error.trim());
    Ok(())
}

/// `None` for a subagent's session, which is a part of the one it is told
/// in.
fn session(agent: Agent, value: &Value) -> Option<PastSession> {
    if value["_meta"]["opencode/child-session"].is_object() {
        return None;
    }
    Some(PastSession {
        id: value["sessionId"].as_str()?.to_owned(),
        title: value["title"].as_str().unwrap_or("Untitled").to_owned(),
        updated_at: value["updatedAt"]
            .as_str()
            .and_then(|value| value.parse::<Timestamp>().ok())
            .map_or(SystemTime::UNIX_EPOCH, SystemTime::from),
        open_elsewhere: false,
        agent: agent.name(),
    })
}

#[derive(Default)]
struct Replay {
    messages: Vec<PastMessage>,
    user_id: Option<String>,
    calls: Calls,
    subagents: Subagents,
}

impl Replay {
    fn update(&mut self, update: &Value) {
        match update["sessionUpdate"].as_str() {
            Some("user_message_chunk") => self.user_chunk(update),
            Some("tool_call" | "tool_call_update") => {
                let events = self.calls.tool(update);
                let events = self.subagents.started(None, events, update);
                self.messages
                    .extend(events.into_iter().map(PastMessage::Agent));
            }
            _ => self
                .messages
                .extend(updates::delta(update).map(PastMessage::Agent)),
        }
    }

    /// A part of a message the user sent: its text, a picture or a file.
    fn user_chunk(&mut self, update: &Value) {
        let content = &update["content"];
        let text = content["text"].as_str().unwrap_or_default();
        let part = Message {
            text: text.to_owned(),
            pictures: content::picture(content).into_iter().collect(),
            files: content::linked_file(content).into_iter().collect(),
            sent_at: None,
        };
        if part.is_empty() {
            return;
        }
        let id = update["messageId"].as_str();
        if id.is_some()
            && id == self.user_id.as_deref()
            && let Some(PastMessage::User(message)) = self.messages.last_mut()
        {
            message.text.push_str(&part.text);
            message.pictures.extend(part.pictures);
            message.files.extend(part.files);
            return;
        }
        self.user_id = id.map(str::to_owned);
        self.messages.push(PastMessage::User(part));
    }

    fn end(mut self) -> Vec<PastMessage> {
        let ended = self.subagents.end_all().into_iter();
        self.messages.extend(ended.map(PastMessage::Agent));
        self.messages
    }
}

pub async fn read(
    agent: Agent,
    program: &Path,
    cwd: &Path,
    id: &str,
) -> anyhow::Result<Vec<PastMessage>> {
    let mut client = Client::start(agent, program, cwd).await?;
    let mut replay = Replay::default();
    client
        .request(
            "session/load",
            json!({ "cwd": cwd, "sessionId": id, "mcpServers": [] }),
            |update| replay.update(&update),
        )
        .await?;
    Ok(replay.end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vortex_agent::AgentEvent;

    /// What a captured `session/list` and `session/load` give.
    fn read_capture(agent: Agent, capture: &str) -> (Vec<PastSession>, Replay) {
        let mut replay = Replay::default();
        let mut listed = Vec::new();
        for line in capture.lines() {
            let record: Value = serde_json::from_str(line).unwrap();
            if record["dir"] != "out" {
                continue;
            }
            let msg = &record["msg"];
            listed.extend(
                content::array(&msg["result"]["sessions"])
                    .iter()
                    .filter_map(|value| session(agent, value)),
            );
            if msg["method"] == "session/update" {
                replay.update(&msg["params"]["update"]);
            }
        }
        (listed, replay)
    }

    fn assert_conversation(replay: &Replay, word: &str) {
        assert!(
            matches!(&replay.messages[0], PastMessage::User(message) if message.text.contains(word))
        );
        assert!(
            matches!(&replay.messages[1], PastMessage::Agent(AgentEvent::TextDelta { text, .. }) if text == "ok")
        );
    }

    #[test]
    fn lists_and_loads_the_stored_conversation() {
        let capture = include_str!("../tests/fixtures/history.jsonl");
        let (listed, replay) = read_capture(Agent::OpenCode, capture);
        assert_eq!(listed[0].title, "Marigold memory test");
        assert!(listed[0].updated_at > SystemTime::UNIX_EPOCH);
        assert_eq!(listed[0].agent, "opencode");
        assert_conversation(&replay, "marigold");
    }

    #[test]
    fn a_reopened_conversation_shows_what_was_sent_and_done() {
        let capture = include_str!("../tests/fixtures/reopened.jsonl");
        let (listed, replay) = read_capture(Agent::OpenCode, capture);
        assert_eq!(listed.len(), 1, "without the subagent's own");
        let messages = replay.end();
        let PastMessage::User(sent) = &messages[0] else {
            panic!("the first is the user's");
        };
        assert_eq!(sent.text, "look at these");
        assert_eq!(sent.pictures[0].media_type, "image/png");
        assert_eq!(sent.files, [std::path::PathBuf::from("/work/note.txt")]);
        let events = messages.iter().filter_map(|message| match message {
            PastMessage::Agent(event) => Some(event),
            PastMessage::User(_) => None,
        });
        let events: Vec<_> = events.collect();
        let called = |name: &str| {
            events
                .iter()
                .any(|event| matches!(event, AgentEvent::ToolCall(call) if call.name == name))
        };
        assert!(called("Edit") && called("AskUserQuestion") && called("Agent"));
        assert!(events.iter().any(
            |event| matches!(event, AgentEvent::ToolResult { patch, .. } if !patch.is_empty())
        ));
        let last = events.last();
        assert!(
            matches!(last, Some(AgentEvent::Subagent(it))
                if matches!(it.change, vortex_agent::SubagentChange::Finished { .. })),
            "nothing of it runs any more: {last:?}"
        );
    }

    #[test]
    fn antigravity_lists_and_loads_the_stored_conversation() {
        let capture = include_str!("../tests/fixtures/antigravity/history.jsonl");
        let (listed, replay) = read_capture(Agent::Antigravity, capture);
        assert_eq!(listed[0].agent, "antigravity");
        assert!(listed[0].updated_at > SystemTime::UNIX_EPOCH);
        assert_conversation(&replay, "marigold");
    }
}
