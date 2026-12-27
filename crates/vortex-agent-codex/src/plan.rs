//! Codex's own plan mode: the plan it ends a turn with is asked about on the
//! card Claude's plans have, and carried out once the user agrees.

use serde_json::{Value, json};
use vortex_agent::{
    AgentEvent, Decision, Message, PermissionMode, PermissionRequest, ToolCall, TurnOutcome,
};

use crate::{
    report,
    translate::{Step, Translator},
};

/// What Claude's tool is called, by which the chat knows a plan.
const TOOL: &str = "ExitPlanMode";
/// As Codex's own terminal says it.
const CARRY_OUT: &str = "Implement the plan.";

/// Where the thread is with a plan.
#[derive(Debug, Default)]
pub(crate) struct Planning {
    /// The mode Vortex was in before plan mode, to carry the plan out in.
    before: PermissionMode,
    /// Codex was put in its plan mode, and stays there until told.
    entered: bool,
    /// The plan of the turn under way, and the item that holds it.
    ready: Option<(String, String)>,
}

/// What the turn under way runs in.
#[derive(Default)]
pub(crate) struct TurnMode {
    of_turn: PermissionMode,
    /// The turn a change that comes too late for it was told in.
    told_in: Option<String>,
}

impl TurnMode {
    pub(crate) fn begins(&mut self, mode: PermissionMode) {
        self.of_turn = mode;
    }
}

/// How much `mode` lets the agent do unasked, to compare two.
fn leeway(mode: PermissionMode) -> u8 {
    match mode {
        PermissionMode::Plan | PermissionMode::DontAsk => 0,
        PermissionMode::AskBeforeEdits => 1,
        PermissionMode::EditAutomatically | PermissionMode::Auto => 2,
        PermissionMode::BypassPermissions => 3,
    }
}

impl Translator {
    /// Keeps the mode to go back to when the user goes to plan mode.
    pub(crate) fn mode_changes_to(&mut self, mode: PermissionMode) {
        if mode == PermissionMode::Plan && self.start.mode != PermissionMode::Plan {
            self.planning.before = self.start.mode;
        }
        self.start.mode = mode;
    }

    /// Takes a mode the user picked. Codex keeps the one a turn started with
    /// until it ends, which matters to a user who wants to be asked now.
    pub(crate) fn pick_mode(&mut self, mode: PermissionMode) -> Vec<AgentEvent> {
        self.mode_changes_to(mode);
        let mut events = vec![AgentEvent::ModeChanged(mode)];
        let told = self.turn.is_some() && self.turn == self.modes.told_in;
        if self.turn.is_some() && !told && leeway(mode) < leeway(self.modes.of_turn) {
            self.modes.told_in.clone_from(&self.turn);
            events.push(AgentEvent::Note(
                "The new mode applies from the next message on. Stop the turn to apply it now."
                    .to_owned(),
            ));
        }
        events
    }

    /// The collaboration mode the next turn asks for. Codex stays in the last
    /// one it was put in, so one that never planned is left alone.
    pub(crate) fn collaboration_mode(&mut self) -> Option<Value> {
        let plans = self.start.mode == PermissionMode::Plan;
        if !plans && !self.planning.entered {
            return None;
        }
        self.planning.entered = plans;
        Some(json!({
            "mode": if plans { "plan" } else { "default" },
            "settings": {
                "model": self.start.model.as_ref()?,
                "reasoning_effort": self.start.effort.map(report::effort_name),
                // None is Codex's own for the mode.
                "developer_instructions": null,
            },
        }))
    }

    pub(crate) fn plan_written(&mut self, id: &str, plan: &str) -> Vec<AgentEvent> {
        self.planning.ready = Some((id.to_owned(), plan.to_owned()));
        vec![AgentEvent::ToolCall(ToolCall {
            id: id.to_owned(),
            parent: None,
            name: TOOL.to_owned(),
            input: json!({ "plan": plan }),
        })]
    }

    /// The card that asks about the turn's plan, once the turn has ended.
    pub(crate) fn ask_about_plan(&mut self, outcome: &TurnOutcome) -> Option<AgentEvent> {
        let (id, plan) = self.planning.ready.take()?;
        if *outcome != TurnOutcome::Completed || self.start.mode != PermissionMode::Plan {
            return None;
        }
        self.approvals
            .insert(id.clone(), (Value::Null, crate::approval::Kind::Plan));
        Some(AgentEvent::PermissionRequest(PermissionRequest {
            id,
            tool: TOOL.to_owned(),
            input: json!({ "plan": plan }),
            description: None,
            remember: None,
            questions: Vec::new(),
            subagent: None,
        }))
    }

    /// Agreed to, the plan is carried out in the mode picked since, or else
    /// in the one from before it. Turned
    /// down, it stays a plan to talk about.
    pub(crate) fn plan_decided(&mut self, id: String, decision: &Decision) -> Step {
        let agreed = !matches!(decision, Decision::Deny { .. });
        let output = if agreed {
            // As Claude's CLI words it, which the chat knows an agreed plan by.
            "User has approved your plan."
        } else {
            "The plan was not agreed to."
        };
        let result = AgentEvent::ToolResult {
            id,
            output: output.to_owned(),
            pictures: Vec::new(),
            is_error: !agreed,
            patch: Vec::new(),
        };
        if !agreed {
            return Step {
                events: vec![result],
                ..Step::default()
            };
        }
        if self.start.mode == PermissionMode::Plan {
            self.start.mode = self.planning.before;
        }
        let mut step =
            self.on_command(vortex_agent::SessionCommand::Send(Message::from(CARRY_OUT)));
        step.events = vec![result, AgentEvent::ModeChanged(self.start.mode)];
        step
    }
}
