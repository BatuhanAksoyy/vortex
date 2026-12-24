//! What the agent tells of its work, as the chat's events.

use std::collections::{HashMap, HashSet};

use serde_json::Value;
use vortex_agent::{AgentEvent, BlockKey, ContextUsage, Effort, ModelOption, SlashCommand};

use crate::{
    Agent,
    content::{self, array},
    patch, tools,
    translate::{Step, Translator},
};

/// The tool calls under way in one conversation.
#[derive(Debug, Default)]
pub struct Calls {
    /// What the agent told of each so far; it says a part at a time.
    told: HashMap<String, Value>,
    shown: HashSet<String>,
}

impl Calls {
    pub fn clear(&mut self) {
        self.told.clear();
        self.shown.clear();
    }

    pub fn tool(&mut self, update: &Value) -> Vec<AgentEvent> {
        let Some(id) = update["toolCallId"].as_str() else {
            return Vec::new();
        };
        let told = self.tell(id, update);
        if told["status"] == "pending" {
            return Vec::new();
        }
        let mut events = Vec::new();
        if self.shown.insert(id.to_owned()) {
            events.extend(tools::calls(&told).into_iter().map(AgentEvent::ToolCall));
        }
        if matches!(told["status"].as_str(), Some("completed" | "failed")) {
            self.told.remove(id);
            events.extend(results(&told));
        }
        events
    }

    /// Everything told of call `id`, with `update` over it.
    fn tell(&mut self, id: &str, update: &Value) -> Value {
        let told = self.told.entry(id.to_owned()).or_default();
        if update["sessionUpdate"] == "tool_call" {
            *told = update.clone();
        } else if let (Some(told), Some(news)) = (told.as_object_mut(), update.as_object()) {
            told.extend(news.clone());
        } else {
            *told = update.clone();
        }
        told.clone()
    }
}

/// What came of the call or calls that `told` reports, now done.
fn results(told: &Value) -> Vec<AgentEvent> {
    let sections = patch::sections(tools::patch_text(told));
    let texts = patch::texts(told);
    let failed = told["status"] == "failed" || exit_code(told) != 0;
    if sections.is_empty() {
        let (name, _) = tools::named(told);
        let (output, pictures) = content::result(&name, told);
        return vec![AgentEvent::ToolResult {
            id: id(told).to_owned(),
            output,
            pictures,
            is_error: failed,
            patch: texts.first().map_or_else(Vec::new, patch::Texts::hunks),
        }];
    }
    let (output, _) = content::result("Edit", told);
    let sections = sections.iter().enumerate();
    sections
        .map(|(index, section)| {
            let changed = texts
                .iter()
                .find(|texts| std::path::Path::new(texts.file).ends_with(section.ends_as()));
            AgentEvent::ToolResult {
                id: patch::part_id(id(told), index),
                output: output.clone(),
                pictures: Vec::new(),
                is_error: failed,
                patch: changed.map_or_else(Vec::new, patch::Texts::hunks),
            }
        })
        .collect()
}

fn id(update: &Value) -> &str {
    update["toolCallId"].as_str().unwrap_or_default()
}

/// How a command ended; one that did not say, or still runs, ended well.
fn exit_code(told: &Value) -> i64 {
    let output = &told["rawOutput"];
    let codes = [&output["metadata"]["exit"], &output["exit_code"]];
    codes
        .into_iter()
        .find_map(Value::as_i64)
        .unwrap_or_default()
}

impl Translator {
    pub(crate) fn on_update(&mut self, update: &Value) -> Step {
        let events = match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk" | "agent_thought_chunk") => {
                delta(update).into_iter().collect()
            }
            Some("tool_call" | "tool_call_update") => {
                let events = self.calls.tool(update);
                self.subagents.started(None, events, update)
            }
            Some("available_commands_update") => {
                vec![AgentEvent::CommandsChanged(commands(update))]
            }
            Some("usage_update") => {
                self.context = usage(update);
                let context = self.context.clone();
                context.map(AgentEvent::ContextUsage).into_iter().collect()
            }
            Some("session_info_update") => self.on_info(&update["_meta"]),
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

fn owned(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}
