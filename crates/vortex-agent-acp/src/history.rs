use std::{path::Path, time::SystemTime};

use jiff::Timestamp;
use serde_json::{Value, json};
use vortex_agent::{Message, PastMessage, PastSession};

use crate::{
    Agent,
    client::Client,
    content,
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
            updates::array(&result["sessions"])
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

fn session(agent: Agent, value: &Value) -> Option<PastSession> {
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
}

impl Replay {
    fn update(&mut self, update: &Value) {
        match update["sessionUpdate"].as_str() {
            Some("user_message_chunk") => self.user_chunk(update),
            Some("tool_call" | "tool_call_update") => {
                self.messages
                    .extend(self.calls.tool(update).into_iter().map(PastMessage::Agent));
            }
            _ => self
                .messages
                .extend(updates::delta(update).map(PastMessage::Agent)),
        }
    }

    fn user_chunk(&mut self, update: &Value) {
        let Some(text) = content::chunk_text(update) else {
            return;
        };
        let id = update["messageId"].as_str();
        if id.is_some()
            && id == self.user_id.as_deref()
            && let Some(PastMessage::User(message)) = self.messages.last_mut()
        {
            message.text.push_str(text);
            return;
        }
        self.user_id = id.map(str::to_owned);
        self.messages.push(PastMessage::User(Message {
            text: text.to_owned(),
            ..Message::default()
        }));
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
    Ok(replay.messages)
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
                updates::array(&msg["result"]["sessions"])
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
    fn antigravity_lists_and_loads_the_stored_conversation() {
        let capture = include_str!("../tests/fixtures/antigravity/history.jsonl");
        let (listed, replay) = read_capture(Agent::Antigravity, capture);
        assert_eq!(listed[0].agent, "antigravity");
        assert!(listed[0].updated_at > SystemTime::UNIX_EPOCH);
        assert_conversation(&replay, "marigold");
    }
}
