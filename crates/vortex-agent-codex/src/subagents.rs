//! Codex's subagents. Each runs on a thread of its own that streams on the
//! same connection; Vortex shows it as an `Agent` call of the main thread, with
//! the subagent's steps inside it, as it shows Claude's.

use std::{collections::HashMap, time::Duration};

use serde_json::{Value, json};
use vortex_agent::{
    AgentEvent, SubagentChange, SubagentEnd, SubagentEvent, SubagentUsage, ToolCall,
};

use crate::{
    items,
    protocol::{
        ItemCompletedNotification, ItemStartedNotification, SubAgentActivityKind, ThreadItem,
        ThreadItemSubAgentActivity, ThreadTokenUsageUpdatedNotification, TurnCompletedNotification,
        TurnStartedNotification, TurnStatus,
    },
    translate::{Translator, decode},
};

/// A subagent the main thread started, by its thread.
#[derive(Debug)]
pub(crate) struct Child {
    /// The id of the activity that started it, which the chat knows it by.
    call: String,
    /// Its running turn, to stop it.
    turn: Option<String>,
    /// What it last wrote, its report once it ends.
    said: String,
    /// When it was started, in Unix milliseconds.
    started_at: i64,
    tool_uses: u64,
    tokens: u64,
}

impl Child {
    fn usage(&self, now: i64) -> SubagentUsage {
        let took = u64::try_from(now.saturating_sub(self.started_at)).unwrap_or_default();
        SubagentUsage {
            tokens: self.tokens,
            tool_uses: self.tool_uses,
            duration: Duration::from_millis(took),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Subagents(HashMap<String, Child>);

impl Subagents {
    pub(crate) fn is_child(&self, thread: &str) -> bool {
        self.0.contains_key(thread)
    }

    /// The call the chat knows the subagent on `thread` by.
    pub(crate) fn call(&self, thread: &str) -> Option<String> {
        self.0.get(thread).map(|child| child.call.clone())
    }

    /// The thread and turn to interrupt to stop the subagent the chat knows
    /// as `call`.
    pub(crate) fn running(&self, call: &str) -> Option<(String, String)> {
        let (thread, child) = self.0.iter().find(|(_, child)| child.call == call)?;
        Some((thread.clone(), child.turn.clone()?))
    }
}

impl Translator {
    /// A main-thread activity that ended a subagent, as of `now`.
    pub(crate) fn subagent_activity(
        &mut self,
        activity: &ThreadItemSubAgentActivity,
        now: i64,
    ) -> Vec<AgentEvent> {
        let end = match activity.kind {
            SubAgentActivityKind::Completed => SubagentEnd::Completed,
            SubAgentActivityKind::Interrupted => SubagentEnd::Stopped,
            _ => return Vec::new(),
        };
        self.subagent_ended(&activity.agent_thread_id, end, now)
    }

    /// A main-thread activity that started a subagent.
    pub(crate) fn subagent_begins(
        &mut self,
        activity: &ThreadItemSubAgentActivity,
        started_at: i64,
    ) -> Vec<AgentEvent> {
        if activity.kind != SubAgentActivityKind::Started {
            return Vec::new();
        }
        // The path names the task the model gave it, as `/root/heron_word`.
        let name = activity.agent_path.rsplit('/').next().unwrap_or_default();
        let description = name.replace('_', " ");
        let call = activity.id.clone();
        self.subagents.0.insert(
            activity.agent_thread_id.clone(),
            Child {
                call: call.clone(),
                turn: None,
                said: String::new(),
                started_at,
                tool_uses: 0,
                tokens: 0,
            },
        );
        let mut events = vec![
            AgentEvent::ToolCall(ToolCall {
                id: call.clone(),
                parent: None,
                name: "Agent".to_owned(),
                input: json!({ "description": description, "model": activity.model }),
            }),
            subagent(
                &call,
                SubagentChange::Started {
                    description,
                    kind: None,
                },
            ),
        ];
        if let Some(model) = &activity.model {
            let model = match &activity.reasoning_effort {
                Some(effort) => format!("{model}, {effort}"),
                None => model.clone(),
            };
            events.push(subagent(&call, SubagentChange::Model(model)));
        }
        events
    }

    fn subagent_ended(&mut self, thread: &str, end: SubagentEnd, now: i64) -> Vec<AgentEvent> {
        let Some(child) = self.subagents.0.remove(thread) else {
            return Vec::new();
        };
        let usage = child.usage(now);
        let summary = child.said;
        vec![
            subagent(
                &child.call,
                SubagentChange::Finished {
                    end,
                    summary: summary.clone(),
                    usage: Some(usage),
                },
            ),
            AgentEvent::ToolResult {
                id: child.call,
                output: summary,
                pictures: Vec::new(),
                is_error: end == SubagentEnd::Failed,
                patch: Vec::new(),
            },
        ]
    }

    /// A notification of subagent thread `thread`: its steps go inside its
    /// call; its turns are not the main thread's.
    pub(crate) fn on_child(
        &mut self,
        thread: &str,
        method: &str,
        params: Value,
    ) -> Vec<AgentEvent> {
        match method {
            "turn/started" => {
                let turn = decode::<TurnStartedNotification>(params).map(|it| it.turn.id);
                if let Some(child) = self.subagents.0.get_mut(thread) {
                    child.turn = turn;
                }
                Vec::new()
            }
            "turn/completed" => self.child_turn_completed(thread, params),
            "item/started" => decode::<ItemStartedNotification>(params)
                .map_or_default(|started| self.child_steps(thread, items::started(&started.item))),
            "thread/tokenUsage/updated" => {
                let used = decode::<ThreadTokenUsageUpdatedNotification>(params);
                if let (Some(used), Some(child)) = (used, self.subagents.0.get_mut(thread)) {
                    let total = used.token_usage.total.total_tokens;
                    child.tokens = u64::try_from(total).unwrap_or_default();
                }
                Vec::new()
            }
            "item/completed" => decode::<ItemCompletedNotification>(params)
                .map_or_default(|completed| self.child_item_completed(thread, &completed.item)),
            _ => Vec::new(),
        }
    }

    fn child_item_completed(&mut self, thread: &str, item: &ThreadItem) -> Vec<AgentEvent> {
        let Some(child) = self.subagents.0.get_mut(thread) else {
            return Vec::new();
        };
        if let ThreadItem::AgentMessage(message) = item {
            child.said.clone_from(&message.text);
            return vec![subagent(
                &child.call,
                SubagentChange::Text(message.text.clone()),
            )];
        }
        self.child_steps(thread, items::completed(item))
    }

    /// A turn that failed or was stopped ends the subagent; a completed one
    /// waits for the main thread's activity saying so.
    fn child_turn_completed(&mut self, thread: &str, params: Value) -> Vec<AgentEvent> {
        let Some(completed) = decode::<TurnCompletedNotification>(params) else {
            return Vec::new();
        };
        if let Some(child) = self.subagents.0.get_mut(thread) {
            child.turn = None;
        }
        let end = match completed.turn.status {
            TurnStatus::Failed => SubagentEnd::Failed,
            TurnStatus::Interrupted => SubagentEnd::Stopped,
            _ => return Vec::new(),
        };
        // A turn's times are in seconds.
        let ended_at = completed.turn.completed_at.unwrap_or_default() * 1000;
        self.subagent_ended(thread, end, ended_at)
    }

    /// `events` of a subagent's item, its calls marked as the subagent's.
    fn child_steps(&mut self, thread: &str, mut events: Vec<AgentEvent>) -> Vec<AgentEvent> {
        let Some(child) = self.subagents.0.get_mut(thread) else {
            return Vec::new();
        };
        for event in &mut events {
            if let AgentEvent::ToolCall(call) = event {
                call.parent = Some(child.call.clone());
                child.tool_uses += 1;
            }
        }
        events
    }
}

fn subagent(call: &str, change: SubagentChange) -> AgentEvent {
    AgentEvent::Subagent(SubagentEvent {
        call: call.to_owned(),
        change,
    })
}
