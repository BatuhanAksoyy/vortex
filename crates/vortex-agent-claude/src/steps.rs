//! The steps the model writes down for itself: one by one with the task
//! tools, or all at once with `TodoWrite`, which of the two the CLI offers.
//! Their calls say little one by one, so the chat is told the list instead.

use std::collections::HashMap;

use serde_json::Value;
use vortex_agent::{AgentEvent, PastMessage, Step, StepState, ToolCall};

#[derive(Default)]
pub(crate) struct Steps {
    /// By the task's number, in the order they were written down. The number
    /// means nothing to `TodoWrite`, which gives the whole list each time.
    list: Vec<(String, Step)>,
    /// What the calls without a result yet do to the list, by call.
    asked: HashMap<String, Asked>,
}

enum Asked {
    Add(String),
    Update {
        task: String,
        state: Option<StepState>,
        text: Option<String>,
        removed: bool,
    },
    Replace(Vec<Step>),
    /// Reads the list, or keeps a subagent's own.
    Nothing,
}

impl Steps {
    /// `events` with the calls that keep the list, and their results, as
    /// the list they leave.
    pub(crate) fn told(&mut self, events: Vec<AgentEvent>) -> Vec<AgentEvent> {
        events
            .into_iter()
            .filter_map(|event| self.follow(event))
            .collect()
    }

    /// The same for a stored conversation.
    pub(crate) fn told_past(messages: Vec<PastMessage>) -> Vec<PastMessage> {
        let mut steps = Self::default();
        let told = messages.into_iter().filter_map(|message| match message {
            PastMessage::Agent(event) => steps.follow(event).map(PastMessage::Agent),
            PastMessage::User(_) => Some(message),
        });
        told.collect()
    }

    fn follow(&mut self, event: AgentEvent) -> Option<AgentEvent> {
        match &event {
            AgentEvent::ToolCall(call) => {
                let Some(asked) = asked(call) else {
                    return Some(event);
                };
                self.asked.insert(call.id.clone(), asked);
                None
            }
            AgentEvent::ToolResult {
                id,
                output,
                is_error,
                ..
            } => {
                let Some(asked) = self.asked.remove(id) else {
                    return Some(event);
                };
                let changed = !is_error && self.take(asked, output);
                changed.then(|| self.list())
            }
            AgentEvent::ConversationReset => {
                self.list.clear();
                Some(event)
            }
            _ => Some(event),
        }
    }

    fn list(&self) -> AgentEvent {
        let steps = self.list.iter().map(|(_, step)| step.clone());
        AgentEvent::Steps(steps.collect())
    }

    /// Whether the list is another one now.
    fn take(&mut self, asked: Asked, output: &str) -> bool {
        match asked {
            Asked::Add(text) => {
                // The CLI starts over once everything is done.
                if self.list.iter().all(|(_, it)| it.state == StepState::Done) {
                    self.list.clear();
                }
                let state = StepState::Pending;
                self.list.push((number(output), Step { text, state }));
                true
            }
            Asked::Update {
                task,
                state,
                text,
                removed,
            } => {
                let Some(at) = self.list.iter().position(|(number, _)| *number == task) else {
                    return false;
                };
                if removed {
                    self.list.remove(at);
                    return true;
                }
                let step = &mut self.list[at].1;
                step.state = state.unwrap_or(step.state);
                step.text = text.unwrap_or_else(|| step.text.clone());
                true
            }
            Asked::Replace(steps) => {
                let steps = steps.into_iter().map(|step| (String::new(), step));
                self.list = steps.collect();
                true
            }
            Asked::Nothing => false,
        }
    }
}

/// The number in `Task #3 created successfully: …`, which only the result
/// tells.
fn number(output: &str) -> String {
    let after = output.split_once('#').map_or("", |(_, after)| after);
    after.chars().take_while(char::is_ascii_digit).collect()
}

/// What `call` does to the list; `None` for any other tool.
fn asked(call: &ToolCall) -> Option<Asked> {
    let text = |key: &str| {
        let text = call.input.get(key).and_then(Value::as_str);
        text.map(str::to_owned)
    };
    Some(match call.name.as_str() {
        "TaskCreate" => Asked::Add(text("subject")?),
        "TaskUpdate" => {
            let status = text("status");
            Asked::Update {
                task: text("taskId")?,
                state: status.as_deref().and_then(state),
                text: text("subject"),
                removed: status.as_deref() == Some("deleted"),
            }
        }
        "TaskList" | "TaskGet" => Asked::Nothing,
        // Subagents share the tasks, but each has todos of its own.
        "TodoWrite" if call.parent.is_some() => Asked::Nothing,
        "TodoWrite" => {
            let todos = call.input.get("todos")?.as_array()?;
            Asked::Replace(todos.iter().filter_map(todo).collect())
        }
        _ => return None,
    })
}

fn todo(todo: &Value) -> Option<Step> {
    let text = |key: &str| todo.get(key).and_then(Value::as_str);
    Some(Step {
        text: text("content")?.to_owned(),
        state: text("status").and_then(state).unwrap_or_default(),
    })
}

fn state(name: &str) -> Option<StepState> {
    match name {
        "pending" => Some(StepState::Pending),
        "in_progress" => Some(StepState::Running),
        "completed" => Some(StepState::Done),
        _ => None,
    }
}
