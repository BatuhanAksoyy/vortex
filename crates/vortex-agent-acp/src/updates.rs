use std::collections::{HashMap, HashSet};

use serde_json::Value;
use vortex_agent::{
    AgentEvent, BlockKey, ContextUsage, Effort, ModelOption, PermissionRequest, Remember,
    SlashCommand,
};

use crate::{
    Agent, content,
    translate::{Step, Translator},
};

#[derive(Default)]
pub struct Calls {
    pending: HashMap<String, Value>,
    shown: HashSet<String>,
    context: Option<ContextUsage>,
}

impl Calls {
    pub fn context(&self) -> Option<ContextUsage> {
        self.context.clone()
    }

    pub fn clear(&mut self) {
        self.pending.clear();
        self.shown.clear();
    }

    pub fn tool(&mut self, update: &Value) -> Vec<AgentEvent> {
        let Some(id) = update["toolCallId"].as_str() else {
            return Vec::new();
        };
        if update["sessionUpdate"] == "tool_call" {
            self.pending.insert(id.to_owned(), update.clone());
        } else if let Some(fields) = self.pending.get_mut(id).and_then(Value::as_object_mut)
            && let Some(changes) = update.as_object()
        {
            fields.extend(changes.clone());
        }
        if update["status"] == "pending" {
            return Vec::new();
        }
        let mut events = Vec::new();
        if self.shown.insert(id.to_owned()) {
            events.push(AgentEvent::ToolCall(content::tool_call(
                self.pending.get(id).unwrap_or(update),
            )));
        }
        if matches!(update["status"].as_str(), Some("completed" | "failed")) {
            self.pending.remove(id);
            events.push(AgentEvent::ToolResult {
                id: id.to_owned(),
                output: content::output(update),
                pictures: Vec::new(),
                is_error: update["status"] == "failed",
                patch: Vec::new(),
            });
        }
        events
    }
}

impl Translator {
    pub(crate) fn on_update(&mut self, update: &Value) -> Step {
        let events = match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk" | "agent_thought_chunk") => {
                delta(update).into_iter().collect()
            }
            Some("tool_call" | "tool_call_update") => self.calls.tool(update),
            Some("available_commands_update") => {
                vec![AgentEvent::CommandsChanged(commands(update))]
            }
            Some("usage_update") => {
                self.calls.context = usage(update);
                self.calls
                    .context()
                    .map(AgentEvent::ContextUsage)
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        };
        Step {
            events,
            ..Step::default()
        }
    }
}

pub fn delta(update: &Value) -> Option<AgentEvent> {
    let text = content::chunk_text(update)?.to_owned();
    let block = BlockKey {
        message_id: update["messageId"].as_str().unwrap_or_default().to_owned(),
        index: 0,
    };
    match update["sessionUpdate"].as_str()? {
        "agent_message_chunk" => Some(AgentEvent::TextDelta { block, text }),
        "agent_thought_chunk" => Some(AgentEvent::ThinkingDelta { block, text }),
        _ => None,
    }
}

pub fn permission(id: &Value, params: &Value) -> PermissionRequest {
    let call = content::tool_call(&params["toolCall"]);
    PermissionRequest {
        id: id.to_string(),
        tool: call.name,
        input: call.input,
        description: params["toolCall"]["title"].as_str().map(str::to_owned),
        remember: array(&params["options"])
            .iter()
            .any(|option| option["kind"] == "allow_always")
            .then_some(Remember::ProjectRule),
        questions: Vec::new(),
        subagent: None,
    }
}

fn commands(update: &Value) -> Vec<SlashCommand> {
    array(&update["availableCommands"])
        .iter()
        .filter_map(|command| {
            Some(SlashCommand {
                name: command["name"].as_str()?.to_owned(),
                description: owned(&command["description"]),
                argument_hint: owned(&command["input"]["hint"]),
                ..SlashCommand::default()
            })
        })
        .collect()
}

fn usage(update: &Value) -> Option<ContextUsage> {
    Some(ContextUsage {
        used_tokens: update["used"].as_u64()?,
        max_tokens: update["size"].as_u64()?,
        percent: None,
        categories: Vec::new(),
    })
}

pub fn models(agent: Agent, options: &[Value]) -> Vec<ModelOption> {
    let Some(model) = options.iter().find(|option| option["id"] == "model") else {
        return Vec::new();
    };
    let selected = model["currentValue"].as_str();
    let efforts = efforts(agent, options);
    array(&model["options"])
        .iter()
        .filter_map(|option| {
            let id = option["value"].as_str()?.to_owned();
            let efforts = if Some(id.as_str()) == selected {
                efforts.clone()
            } else {
                Vec::new()
            };
            Some(ModelOption {
                fast: false,
                resolved: id.clone(),
                id,
                name: owned(&option["name"]),
                description: owned(&option["description"]),
                efforts,
            })
        })
        .collect()
}

pub fn effort(agent: Agent, options: &[Value]) -> Option<Effort> {
    serde_json::from_value(Value::String(current(options, agent.effort_option())?)).ok()
}

fn efforts(agent: Agent, options: &[Value]) -> Vec<Effort> {
    options
        .iter()
        .find(|option| option["id"] == agent.effort_option())
        .map_or_else(Vec::new, |option| {
            let mut efforts: Vec<Effort> = array(&option["options"])
                .iter()
                .filter_map(|effort| serde_json::from_value(effort["value"].clone()).ok())
                .collect();
            efforts.sort_unstable();
            efforts.dedup();
            efforts
        })
}

pub fn current(options: &[Value], id: &str) -> Option<String> {
    options.iter().find(|option| option["id"] == id)?["currentValue"]
        .as_str()
        .map(str::to_owned)
}

pub fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn owned(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}
