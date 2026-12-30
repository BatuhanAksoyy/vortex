//! The app-server's notifications: a turn's progress, its items, and what
//! the account and context have spent.

use std::time::Duration;

use serde_json::Value;
use vortex_agent::{AgentEvent, BlockKey, Compaction, Step as PlanStep, StepState, TurnOutcome};

use crate::{
    items,
    protocol::{
        AccountRateLimitsUpdatedNotification, AgentMessageDeltaNotification,
        CommandExecutionOutputDeltaNotification, ItemCompletedNotification,
        ItemStartedNotification, ModelReroutedNotification, ThreadItem,
        ThreadTokenUsageUpdatedNotification, TurnCompletedNotification, TurnError, TurnPlanStep,
        TurnPlanStepStatus, TurnPlanUpdatedNotification, TurnStartedNotification, TurnStatus,
    },
    report,
    translate::{Step, Translator, decode},
    trouble,
};

/// Which thread a notification is about.
enum Route {
    Main,
    /// A subagent's, by its thread id.
    Child(String),
    /// One Vortex did not start, such as another client's.
    Other,
}

impl Translator {
    pub(crate) fn on_notification(&mut self, method: &str, params: Value) -> Step {
        let thread = params.get("threadId").and_then(Value::as_str);
        let events = match thread.map(|thread| self.route(thread)) {
            Some(Route::Child(thread)) => self.on_child(&thread, method, params),
            Some(Route::Other) => Vec::new(),
            Some(Route::Main) | None => self.on_main(method, params),
        };
        Step {
            events,
            out: self.due(),
            ..Step::default()
        }
    }

    fn route(&self, thread: &str) -> Route {
        if self.subagents.is_child(thread) {
            Route::Child(thread.to_owned())
        } else if self.thread.as_deref().is_some_and(|main| main != thread) {
            Route::Other
        } else {
            Route::Main
        }
    }

    fn on_main(&mut self, method: &str, params: Value) -> Vec<AgentEvent> {
        match method {
            "turn/started" => {
                let started = decode::<TurnStartedNotification>(params);
                self.turn = started.map(|started| started.turn.id);
                Vec::new()
            }
            "turn/completed" => self.turn_completed(params),
            "item/started" => decode::<ItemStartedNotification>(params).map_or_default(|started| {
                self.thought_item_started(&started);
                self.item_started(&started.item, started.started_at_ms)
            }),
            "item/completed" => decode::<ItemCompletedNotification>(params)
                .map_or_default(|completed| self.item_completed(&completed)),
            "item/agentMessage/delta" => self.text_delta(params),
            "item/commandExecution/outputDelta" => output_delta(params).into_iter().collect(),
            "item/reasoning/summaryTextDelta" => self.thinking_delta(params),
            "thread/tokenUsage/updated" => self.token_usage(params),
            "account/rateLimits/updated" => decode::<AccountRateLimitsUpdatedNotification>(params)
                .map_or_default(|updated| {
                    vec![AgentEvent::Usage(report::usage(
                        &updated.rate_limits,
                        false,
                    ))]
                }),
            _ => beside_the_turn(method, params),
        }
    }

    fn item_started(&mut self, item: &ThreadItem, started_at: i64) -> Vec<AgentEvent> {
        if let ThreadItem::SubAgentActivity(activity) = item {
            return self.subagent_begins(activity, started_at);
        }
        if let ThreadItem::FileChange(change) = item {
            let changes = change.changes.iter().map(items::file_change).collect();
            self.changed_files.insert(change.id.clone(), changes);
        }
        if matches!(item, ThreadItem::ContextCompaction(_)) {
            self.compact_before = Some(self.context.as_ref().map_or(0, |usage| usage.used_tokens));
            return vec![AgentEvent::Compacting(true)];
        }
        items::started(item)
    }

    fn item_completed(&mut self, completed: &ItemCompletedNotification) -> Vec<AgentEvent> {
        let item = &completed.item;
        match item {
            ThreadItem::AgentMessage(message) => {
                let block = BlockKey {
                    message_id: message.id.clone(),
                    index: 0,
                };
                self.rest(&message.id, &message.text)
                    .map(|text| AgentEvent::TextDelta { block, text })
                    .into_iter()
                    .collect()
            }
            ThreadItem::Reasoning(thought) => {
                self.thought_completed(thought, completed.completed_at_ms)
            }
            ThreadItem::SubAgentActivity(activity) => {
                self.subagent_activity(activity, completed.completed_at_ms)
            }
            ThreadItem::Plan(plan) => self.plan_written(&plan.id, &plan.text),
            _ => items::completed(item),
        }
    }

    /// The text of an item that came whole; `None` once its deltas spelled
    /// it out.
    fn rest(&mut self, id: &str, full: &str) -> Option<String> {
        let streamed = self.streamed.remove(id);
        (!streamed && !full.is_empty()).then(|| full.to_owned())
    }

    fn text_delta(&mut self, params: Value) -> Vec<AgentEvent> {
        let Some(delta) = decode::<AgentMessageDeltaNotification>(params) else {
            return Vec::new();
        };
        self.streamed.insert(delta.item_id.clone());
        let block = BlockKey {
            message_id: delta.item_id,
            index: 0,
        };
        vec![AgentEvent::TextDelta {
            block,
            text: delta.delta,
        }]
    }

    fn token_usage(&mut self, params: Value) -> Vec<AgentEvent> {
        let Some(updated) = decode::<ThreadTokenUsageUpdatedNotification>(params) else {
            return Vec::new();
        };
        self.spent = report::spent(&updated.token_usage);
        self.context = report::context(&updated.token_usage);
        let reasoning = updated.token_usage.last.reasoning_output_tokens;
        let thought = self.thought_tokens(reasoning);
        thought
            .into_iter()
            .chain(self.context.clone().map(AgentEvent::ContextUsage))
            .collect()
    }

    fn finish_compaction(&mut self, outcome: &TurnOutcome) -> Option<AgentEvent> {
        let requested = std::mem::take(&mut self.compact_requested);
        let before = self.compact_before.take()?;
        Some(if *outcome == TurnOutcome::Completed {
            AgentEvent::Compacted(Compaction {
                automatic: !requested,
                before,
                // A compaction usage update counts the compaction request.
                after: None,
            })
        } else {
            AgentEvent::CompactFailed
        })
    }

    fn turn_completed(&mut self, params: Value) -> Vec<AgentEvent> {
        let Some(completed) = decode::<TurnCompletedNotification>(params) else {
            return Vec::new();
        };
        self.turn = None;
        let turn = completed.turn;
        let outcome = match turn.status {
            TurnStatus::Interrupted => TurnOutcome::Interrupted,
            TurnStatus::Failed => TurnOutcome::Failed(why_failed(turn.error.as_ref())),
            _ => TurnOutcome::Completed,
        };
        let mut events = vec![AgentEvent::SpentTokens(self.spent)];
        if let Some(took) = turn.duration_ms.and_then(|ms| u64::try_from(ms).ok()) {
            events.push(AgentEvent::TurnTook {
                duration: Duration::from_millis(took),
                ended_at: None,
            });
        }
        if let Some(compaction) = self.finish_compaction(&outcome) {
            events.push(compaction);
        }
        let plan = self.ask_about_plan(&outcome);
        events.extend(self.ends(outcome));
        events.extend(plan);
        events
    }
}

pub fn why_failed(error: Option<&TurnError>) -> String {
    error.map_or_else(
        || "The turn failed.".to_owned(),
        |error| error.message.clone(),
    )
}

/// The steps, and what goes wrong.
fn beside_the_turn(method: &str, params: Value) -> Vec<AgentEvent> {
    if method != "turn/plan/updated" {
        return troubles(method, params);
    }
    decode::<TurnPlanUpdatedNotification>(params)
        .map_or_default(|updated| vec![AgentEvent::Steps(steps(updated.plan))])
}

/// The steps Codex wrote down with its plan tool.
fn steps(plan: Vec<TurnPlanStep>) -> Vec<PlanStep> {
    let steps = plan.into_iter().map(|step| PlanStep {
        text: step.step,
        state: match step.status {
            TurnPlanStepStatus::InProgress => StepState::Running,
            TurnPlanStepStatus::Completed => StepState::Done,
            TurnPlanStepStatus::Pending | TurnPlanStepStatus::Unrecognized => StepState::Pending,
        },
    });
    steps.collect()
}

/// What a running command printed since the last time.
fn output_delta(params: Value) -> Option<AgentEvent> {
    let printed = decode::<CommandExecutionOutputDeltaNotification>(params)?;
    Some(AgentEvent::ToolOutput {
        id: printed.item_id,
        text: printed.delta,
    })
}

fn rerouted(rerouted: &ModelReroutedNotification) -> Vec<AgentEvent> {
    let (from, to) = (&rerouted.from_model, &rerouted.to_model);
    let note = format!("Codex answered this with {to} instead of {from}");
    vec![
        AgentEvent::ModelChanged(rerouted.to_model.clone()),
        AgentEvent::Note(note),
    ]
}

/// What Codex says beside its answer.
fn troubles(method: &str, params: Value) -> Vec<AgentEvent> {
    let told = match method {
        "model/rerouted" => {
            return decode::<ModelReroutedNotification>(params).map_or_default(|it| rerouted(&it));
        }
        "error" => trouble::retrying(&params),
        "warning" | "configWarning" => trouble::warning(&params),
        "mcpServer/startupStatus/updated" => trouble::server_not_started(&params),
        _ => None,
    };
    told.into_iter().collect()
}
