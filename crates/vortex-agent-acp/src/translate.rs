//! The session's state between Vortex and the agent: what was asked, what
//! the agent says, and what it is waiting for.

use std::{collections::HashMap, time::SystemTime};

use serde_json::{Value, json};
use vortex_agent::{
    AgentEvent, ContextUsage, Effort, Hooks, Message, ModelOption, PermissionMode, SessionCommand,
    SubagentChange, SubagentEvent, ToolServer, TurnOutcome,
};

use crate::{
    Agent, content,
    install::too_old,
    rpc,
    rpc::{Incoming, Refusal},
    subagents::{self, Subagents},
    trouble,
    updates::Calls,
};

mod approval;
mod controls;

/// How the session starts.
#[derive(Clone, Debug, Default)]
pub struct Start {
    pub agent: Agent,
    pub cwd: String,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub mode: PermissionMode,
    /// A stored session to continue.
    pub resume: Option<String>,
    pub tools: Option<ToolServer>,
    /// Text for the agent's system prompt, for one that takes it in the
    /// session request and not from its configuration.
    pub instructions: Option<String>,
}

/// What one input makes: events for the chat and messages for the agent.
#[derive(Debug, Default)]
pub struct Step {
    pub events: Vec<AgentEvent>,
    pub out: Vec<Value>,
    /// Set when the session cannot go on, with why.
    pub exit: Option<String>,
}

impl Step {
    pub(crate) fn event(event: AgentEvent) -> Self {
        Self {
            events: vec![event],
            ..Self::default()
        }
    }

    pub(crate) fn out(out: Value) -> Self {
        Self {
            out: vec![out],
            ..Self::default()
        }
    }
}

/// What a request of Vortex's was, to read its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Initialize,
    Session,
    Prompt,
    Model(String),
    Effort,
    Mode(PermissionMode),
    InitialMode(PermissionMode),
    Steer(Message),
}

#[derive(Default)]
pub struct Translator {
    pub(crate) start: Start,
    next_id: i64,
    asked: HashMap<i64, Asked>,
    pub(crate) session: Option<String>,
    version: Option<String>,
    /// Sent before the session was there.
    queued: std::collections::VecDeque<Message>,
    /// The running turn's prompt request.
    prompting: Option<i64>,
    /// What the agent asked and waits to hear.
    waiting: approval::Waiting,
    pub(crate) models: Vec<ModelOption>,
    /// The model the session runs on.
    pub(crate) model: String,
    effort: Option<Effort>,
    pub(crate) context: Option<ContextUsage>,
    pub(crate) calls: Calls,
    pub(crate) subagents: Subagents,
    /// The agent only knows plan and build, and asks what its own rules say
    /// to ask. Bypass is its desktop app's "Auto-accept permissions": every
    /// request is answered "once" as it arrives, which is Vortex's to do.
    approval: PermissionMode,
}

impl Translator {
    #[must_use]
    pub fn new(start: Start) -> Self {
        Self {
            approval: start.mode,
            start,
            next_id: 1,
            ..Self::default()
        }
    }

    /// The name of the model the session runs on, as the agent lists it.
    #[must_use]
    pub fn model_name(&self) -> Option<String> {
        let current = self.models.iter().find(|option| option.id == self.model)?;
        Some(current.name.clone())
    }

    /// The first message: introducing Vortex.
    pub fn begin(&mut self) -> Value {
        self.ask("initialize", rpc::initialize_params(), Asked::Initialize)
    }

    fn ask(&mut self, method: &str, params: Value, asked: Asked) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.asked.insert(id, asked);
        rpc::request(id, method, params)
    }

    pub fn on_line(&mut self, line: &str) -> Step {
        match Incoming::parse(line) {
            Some(Incoming::Response { id, result }) => self.answered(id, result),
            Some(Incoming::Notification { method, params }) => match method.as_str() {
                "session/update" => self.on_update(&params["update"]),
                subagents::UPDATE => Step {
                    events: self.subagents.on_update(self.session.as_deref(), &params),
                    ..Step::default()
                },
                _ => Step::default(),
            },
            Some(Incoming::Request { id, method, params }) => self.on_request(id, &method, &params),
            None => Step::default(),
        }
    }

    fn answered(&mut self, id: i64, result: Result<Value, Refusal>) -> Step {
        let Some(asked) = self.asked.remove(&id) else {
            return Step::default();
        };
        let mut step = self.response_step(id, asked, result);
        if step.exit.is_none() {
            step.out.extend(self.next_prompt().out);
        }
        step
    }

    fn response_step(&mut self, id: i64, asked: Asked, result: Result<Value, Refusal>) -> Step {
        if asked == Asked::Prompt {
            return self.turn_ended(id, result);
        }
        match result {
            Ok(result) => self.control_answer(asked, &result),
            Err(refusal) => self.refused(asked, refusal.message),
        }
    }

    fn refused(&mut self, asked: Asked, error: String) -> Step {
        match asked {
            Asked::Initialize | Asked::Session | Asked::InitialMode(_) => Step {
                exit: Some(error),
                ..Step::default()
            },
            Asked::Model(_) => {
                self.start.effort = None;
                Step::event(AgentEvent::CommandFailed(error))
            }
            Asked::Steer(message) => self.send_after(message),
            _ => Step::event(AgentEvent::CommandFailed(error)),
        }
    }

    fn initialized(&mut self, result: &Value) -> Step {
        self.version = result["agentInfo"]["version"].as_str().map(str::to_owned);
        let too_old = |version: &String| too_old(self.start.agent, version);
        if let Some(why) = self.version.as_ref().and_then(too_old) {
            return Step {
                exit: Some(why),
                ..Step::default()
            };
        }
        let mut params = json!({
            "cwd": self.start.cwd,
            "mcpServers": mcp_servers(self.start.tools.as_ref()),
        });
        if let Some(text) = &self.start.instructions {
            params["_meta"] = json!({ "antigravity": { "systemPrompt": { "append": text } } });
        }
        let method = match &self.start.resume {
            Some(id) => {
                params["sessionId"] = json!(id);
                "session/resume"
            }
            None => "session/new",
        };
        Step::out(self.ask(method, params, Asked::Session))
    }

    fn turn_ended(&mut self, id: i64, result: Result<Value, Refusal>) -> Step {
        if self.prompting == Some(id) {
            self.prompting = None;
        }
        let limit = trouble::limit(&result, SystemTime::now());
        let outcome = trouble::outcome(result);
        self.waiting.clear();
        self.calls.clear();
        // A message the turn did not take goes next, so nothing ended yet.
        let goes_on = outcome == TurnOutcome::Completed && !self.queued.is_empty();
        let ended = (!goes_on).then_some(AgentEvent::TurnEnded(outcome));
        Step {
            events: limit
                .map(AgentEvent::Usage)
                .into_iter()
                .chain(ended)
                .collect(),
            ..Step::default()
        }
    }

    /// Keeps a message the running turn did not take for after it.
    pub(crate) fn send_after(&mut self, message: Message) -> Step {
        self.queued.push_front(message);
        Step::default()
    }

    pub fn on_command(&mut self, command: SessionCommand) -> Step {
        match command {
            SessionCommand::Send(message) => self.prompt(&message),
            SessionCommand::Steer(message) => self.steer(&message),
            SessionCommand::Interrupt => self.cancel(),
            SessionCommand::Permission {
                request_id,
                decision,
            } => self.decide(&request_id, &decision),
            SessionCommand::SetModel(model) => {
                self.set_model(model).map_or_else(Step::default, Step::out)
            }
            SessionCommand::SetEffort(effort) => self
                .set_effort(effort)
                .map_or_else(Step::default, Step::out),
            SessionCommand::SetMode(mode) => {
                self.approval = mode;
                self.set_mode(mode, Asked::Mode(mode))
                    .map_or_else(Step::default, Step::out)
            }
            command => self.answer(&command),
        }
    }

    /// What a command the agent is not asked about comes back as.
    fn answer(&self, command: &SessionCommand) -> Step {
        let event = match command {
            SessionCommand::RefreshModels => AgentEvent::ModelsChanged(self.models.clone()),
            SessionCommand::RefreshSkills => AgentEvent::Skills(Vec::new()),
            SessionCommand::RefreshHooks => AgentEvent::Hooks(Hooks::default()),
            SessionCommand::RefreshEffort => AgentEvent::EffortChanged(self.effort),
            SessionCommand::RefreshContext => match self.context.clone() {
                Some(context) => AgentEvent::ContextUsage(context),
                None => return Step::default(),
            },
            // The protocol stops only the conversation's own turn.
            SessionCommand::StopSubagent(call) => AgentEvent::Subagent(SubagentEvent {
                call: call.clone(),
                change: SubagentChange::StopFailed,
            }),
            _ => return Step::default(),
        };
        Step::event(event)
    }

    fn prompt(&mut self, message: &Message) -> Step {
        let Some(session) = self.session.clone() else {
            self.queued.push_back(message.clone());
            return Step::default();
        };
        if self.prompting.is_some() || self.configuring() {
            self.queued.push_back(message.clone());
            return Step::default();
        }
        let params = json!({ "sessionId": session, "prompt": content::prompt(message) });
        let out = self.ask("session/prompt", params, Asked::Prompt);
        self.prompting = out["id"].as_i64();
        Step::out(out)
    }

    fn configuring(&self) -> bool {
        self.asked.values().any(|asked| {
            matches!(
                asked,
                Asked::Model(_) | Asked::Mode(_) | Asked::InitialMode(_) | Asked::Effort
            )
        })
    }

    fn next_prompt(&mut self) -> Step {
        if self.session.is_none() || self.prompting.is_some() || self.configuring() {
            return Step::default();
        }
        self.queued
            .pop_front()
            .map_or_else(Step::default, |message| self.prompt(&message))
    }

    /// Joins the running turn through the agent's steering extension; a
    /// turn starts when none runs.
    fn steer(&mut self, message: &Message) -> Step {
        let Some(session) = self.session.clone().filter(|_| self.prompting.is_some()) else {
            return self.prompt(message);
        };
        let params = json!({ "sessionId": session, "prompt": content::prompt(message) });
        Step::out(self.ask("_session/steering", params, Asked::Steer(message.clone())))
    }

    /// The protocol asks the client to answer what waits as cancelled.
    fn cancel(&mut self) -> Step {
        if self.prompting.is_none() && !self.queued.is_empty() {
            self.queued.clear();
            return Step::event(AgentEvent::TurnEnded(TurnOutcome::Interrupted));
        }
        let Some(session) = self.session.clone() else {
            return Step::default();
        };
        let mut out = self.waiting.cancelled();
        out.push(rpc::notification(
            "session/cancel",
            json!({ "sessionId": session }),
        ));
        Step {
            out,
            ..Step::default()
        }
    }
}

/// Vortex's tools as the MCP servers a session gets.
fn mcp_servers(tools: Option<&ToolServer>) -> Value {
    let servers = tools.map(|tools| {
        let env: Vec<Value> = (tools.env.iter())
            .map(|(name, value)| json!({ "name": name, "value": value }))
            .collect();
        json!({ "name": tools.name, "command": tools.command, "args": tools.args, "env": env })
    });
    json!(servers.into_iter().collect::<Vec<_>>())
}
