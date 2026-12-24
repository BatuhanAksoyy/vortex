//! `OpenCode`'s subagents. Each has a session of its own, whose updates come
//! beside the conversation's and go on after its turn; Vortex shows it as
//! the call that started it, with its steps inside.

use std::collections::HashMap;

use serde_json::{Value, json};
use vortex_agent::{
    AgentEvent, PermissionRequest, SubagentChange, SubagentEnd, SubagentEvent, ToolCall,
};

use crate::{content, updates::Calls};

/// The notification an update of a subagent comes in.
pub const UPDATE: &str = "opencode/session/child_update";

#[derive(Debug)]
struct Child {
    /// The call that started it, by which the chat knows it.
    call: String,
    calls: Calls,
    /// What it is writing: the message, and its words so far.
    writes: Option<(String, String)>,
    /// What it wrote last, its report once it ends.
    said: String,
    ended: bool,
}

/// A call for a subagent whose session is not known yet.
#[derive(Debug)]
struct Starting {
    /// The session that made the call; `None` for the conversation's own.
    by: Option<String>,
    call: String,
    description: String,
}

#[derive(Debug, Default)]
pub struct Subagents {
    children: HashMap<String, Child>,
    starting: Vec<Starting>,
    /// What a subagent was told since it ended, by its session.
    words: HashMap<String, String>,
}

impl Subagents {
    /// `events` of the tool update `update` in session `by`, with those of
    /// the subagents it starts.
    pub fn started(
        &mut self,
        by: Option<&str>,
        events: Vec<AgentEvent>,
        update: &Value,
    ) -> Vec<AgentEvent> {
        let mut all = Vec::new();
        for event in events {
            match event {
                AgentEvent::ToolCall(call) if call.name == "Agent" => {
                    all.extend(self.starts(by, call));
                }
                AgentEvent::ToolCall(call) if call.name == "SendMessage" => {
                    self.is_told(&update["rawInput"]);
                    all.push(AgentEvent::ToolCall(call));
                }
                AgentEvent::ToolResult { ref id, .. } if self.runs_on(id, update) => {}
                event => all.push(event),
            }
        }
        all
    }

    fn starts(&mut self, by: Option<&str>, call: ToolCall) -> [AgentEvent; 2] {
        let text = |key: &str| call.input[key].as_str().map(str::to_owned);
        let description = text("description").unwrap_or_default();
        let kind = text("subagent_type");
        let id = call.id.clone();
        self.starting.push(Starting {
            by: by.map(str::to_owned),
            call: id.clone(),
            description: description.clone(),
        });
        let started = SubagentChange::Started { description, kind };
        [AgentEvent::ToolCall(call), event(&id, started)]
    }

    /// Keeps what a call says to a subagent until it goes on with it.
    fn is_told(&mut self, input: &Value) {
        let (to, words) = (input["sessionID"].as_str(), input["prompt"].as_str());
        if let (Some(to), Some(words)) = (to, words) {
            self.words.insert(to.to_owned(), words.to_owned());
        }
    }

    /// Whether `update`, the result of call `id`, only says that the
    /// subagent works on; its session tells what comes of it.
    fn runs_on(&mut self, id: &str, update: &Value) -> bool {
        let index = self.starting.iter().position(|it| it.call == id);
        let starting = index.map(|index| self.starting.remove(index));
        let told = &update["rawOutput"]["metadata"];
        let Some(session) = told["sessionID"].as_str() else {
            return false;
        };
        if let Some(starting) = starting {
            self.adopt(session, starting.call);
        }
        told["status"] == "running"
    }

    /// Ends those whose end was not told, as in a stored conversation, which
    /// holds only the calls that started them.
    pub fn end_all(&mut self) -> Vec<AgentEvent> {
        let ended = self.children.drain().map(|(_, child)| {
            let finished = SubagentChange::Finished {
                end: SubagentEnd::Completed,
                summary: child.said,
                usage: None,
            };
            event(&child.call, finished)
        });
        ended.collect()
    }

    fn adopt(&mut self, session: &str, call: String) {
        let child = Child {
            call,
            calls: Calls::default(),
            writes: None,
            said: String::new(),
            ended: false,
        };
        self.children.entry(session.to_owned()).or_insert(child);
    }

    /// An update of a subagent, with whose it is around it.
    pub fn on_update(&mut self, root: Option<&str>, params: &Value) -> Vec<AgentEvent> {
        let Some(session) = params["childSessionId"].as_str() else {
            return Vec::new();
        };
        let mut events = self.meet(session, root, params);
        let Some(child) = self.children.get_mut(session) else {
            return events;
        };
        if params["type"] == "status" {
            let words = self.words.remove(session);
            events.extend(child.status(params, words));
            return events;
        }
        let update = &params["update"];
        if let Some(text) = content::chunk_text(update).filter(|_| says(update)) {
            events.extend(child.writes(update["messageId"].as_str().unwrap_or_default(), text));
            return events;
        }
        if !matches!(
            update["sessionUpdate"].as_str(),
            Some("tool_call" | "tool_call_update")
        ) {
            return events;
        }
        events.extend(child.wrote());
        let call = child.call.clone();
        let mut steps = child.calls.tool(update);
        for step in &mut steps {
            if let AgentEvent::ToolCall(step) = step {
                step.parent = Some(call.clone());
            }
        }
        events.extend(self.started(Some(session), steps, update));
        events
    }

    /// Ties a subagent first heard of to the call that started it; one no
    /// call started, such as a plugin's, gets a call of its own.
    fn meet(&mut self, session: &str, root: Option<&str>, params: &Value) -> Vec<AgentEvent> {
        if self.children.contains_key(session) {
            return Vec::new();
        }
        let by = params["parentSessionId"].as_str();
        let by = by.filter(|by| Some(*by) != root);
        let title = params["title"].as_str().unwrap_or_default();
        let theirs = |it: &Starting| it.by.as_deref() == by;
        let index = (self.starting.iter())
            .position(|it| theirs(it) && it.description == title)
            .or_else(|| self.starting.iter().position(theirs));
        if let Some(index) = index {
            let call = self.starting.remove(index).call;
            self.adopt(session, call);
            return Vec::new();
        }
        let call = ToolCall {
            id: session.to_owned(),
            parent: by.and_then(|by| Some(self.children.get(by)?.call.clone())),
            name: "Agent".to_owned(),
            input: json!({ "description": title, "run_in_background": true }),
        };
        let events = self.starts(by, call).into();
        self.starting.pop();
        self.adopt(session, session.to_owned());
        events
    }

    /// Marks `request` as asked by the subagent the call in `asked` is of.
    pub fn sign(&self, request: &mut PermissionRequest, asked: &Value) {
        let meta = &asked["_meta"]["opencode/child-session"]["id"];
        let call = asked["toolCallId"].as_str().unwrap_or_default();
        let session = meta.as_str().or_else(|| Some(call.split_once(':')?.0));
        let child = session.and_then(|session| self.children.get(session));
        request.subagent = child.map(|child| child.call.clone());
    }
}

fn says(update: &Value) -> bool {
    update["sessionUpdate"] == "agent_message_chunk"
}

impl Child {
    fn status(&mut self, params: &Value, words: Option<String>) -> Vec<AgentEvent> {
        let end = match params["status"].as_str() {
            Some("running") if self.ended => {
                self.ended = false;
                let message = words.unwrap_or_else(|| "What it started has reported back".into());
                return vec![event(&self.call, SubagentChange::Resumed { message })];
            }
            Some("completed") => SubagentEnd::Completed,
            Some("failed") => SubagentEnd::Failed,
            Some("interrupted") => SubagentEnd::Stopped,
            _ => return Vec::new(),
        };
        self.ended = true;
        let mut events: Vec<AgentEvent> = self.wrote().into_iter().collect();
        let why = params["error"]["message"].as_str();
        let finished = SubagentChange::Finished {
            end,
            summary: why.unwrap_or(&self.said).to_owned(),
            usage: None,
        };
        events.push(event(&self.call, finished));
        events
    }

    /// Takes `text` of `message`; gives the message before it, now whole.
    fn writes(&mut self, message: &str, text: &str) -> Option<AgentEvent> {
        match &mut self.writes {
            Some((last, words)) if last == message => {
                words.push_str(text);
                None
            }
            _ => {
                let before = self.wrote();
                self.writes = Some((message.to_owned(), text.to_owned()));
                before
            }
        }
    }

    /// What it was writing, now whole.
    fn wrote(&mut self) -> Option<AgentEvent> {
        let (_, words) = self.writes.take()?;
        self.said.clone_from(&words);
        Some(event(&self.call, SubagentChange::Text(words)))
    }
}

fn event(call: &str, change: SubagentChange) -> AgentEvent {
    AgentEvent::Subagent(SubagentEvent {
        call: call.to_owned(),
        change,
    })
}
