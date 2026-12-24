//! Vortex's session commands as app-server requests.

use base64::Engine as _;
use serde_json::{Value, json};
use vortex_agent::{AgentEvent, Hooks, Message, SessionCommand, SlashCommand};

use crate::{
    approval, report,
    translate::{Step, Translator},
};

/// Commands Vortex can run directly while using the Codex app-server.
pub(crate) fn slash_commands() -> Vec<SlashCommand> {
    [
        ("model", "Choose the model", "<optional model>", &[][..]),
        ("usage", "Show plan usage", "", &["cost", "stats"]),
        ("context", "Show context usage", "", &[]),
        ("new", "Start a new conversation", "", &["clear", "reset"]),
        ("compact", "Compact the conversation", "", &[]),
        (
            "review",
            "Review code changes",
            "<optional instructions>",
            &[],
        ),
    ]
    .into_iter()
    .map(|(name, description, argument_hint, aliases)| SlashCommand {
        name: name.to_owned(),
        description: description.to_owned(),
        argument_hint: argument_hint.to_owned(),
        aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
    })
    .collect()
}

impl Translator {
    pub fn on_command(&mut self, command: SessionCommand) -> Step {
        match command {
            SessionCommand::Send(message) => self.send(&message, false),
            SessionCommand::Steer(message) => self.send(&message, true),
            SessionCommand::Permission {
                request_id,
                decision,
            } => self.decide(&request_id, &decision),
            SessionCommand::Interrupt => self.interrupt().map_or_default(sending),
            SessionCommand::RefreshUsage => {
                sending(self.ask("account/rateLimits/read", Value::Null))
            }
            SessionCommand::RefreshModels => sending(self.ask("model/list", json!({}))),
            SessionCommand::SetMode(mode) => Step {
                events: self.pick_mode(mode),
                ..Step::default()
            },
            SessionCommand::StopSubagent(call) => self.stop_subagent(&call).map_or_default(sending),
            command => self.answer(command).map_or_default(reporting),
        }
    }

    /// What a command Codex is not asked about comes back as: a choice kept
    /// for the next turn, or what Vortex knows already.
    fn answer(&mut self, command: SessionCommand) -> Option<AgentEvent> {
        let event = match command {
            SessionCommand::SetModel(model) => {
                self.start.model = Some(model.clone());
                AgentEvent::ModelChanged(model)
            }
            SessionCommand::SetEffort(effort) => {
                self.start.effort = Some(effort);
                AgentEvent::EffortChanged(Some(effort))
            }
            SessionCommand::RefreshEffort => AgentEvent::EffortChanged(self.start.effort),
            SessionCommand::RefreshContext => AgentEvent::ContextUsage(self.context.clone()?),
            command => return unsupported(command),
        };
        Some(event)
    }

    /// Starts a turn with `message`, or with `steer` has the running turn
    /// take it.
    fn send(&mut self, message: &Message, steer: bool) -> Step {
        let Some(thread) = self.thread.clone() else {
            self.queued.push(message.clone());
            return Step::default();
        };
        if let Some((method, params)) = slash_request(message, &thread) {
            return self.run_slash(method, params);
        }
        let input = input(message);
        let out = if let Some(turn) = self.turn.clone().filter(|_| steer) {
            self.ask(
                "turn/steer",
                json!({ "threadId": thread, "expectedTurnId": turn, "input": input }),
            )
        } else {
            let mut params = self.turn_params(&thread, &input);
            self.modes.begins(self.start.mode);
            if let Some(mode) = self.collaboration_mode() {
                params["collaborationMode"] = mode;
            }
            self.ask("turn/start", params)
        };
        sending(out)
    }

    fn run_slash(&mut self, method: &str, params: Value) -> Step {
        if self.turn.is_some() {
            return reporting(AgentEvent::CommandFailed(
                "Wait for the current turn to finish before running this command.".to_owned(),
            ));
        }
        sending(self.ask(method, params))
    }

    fn turn_params(&self, thread: &str, input: &[Value]) -> Value {
        let mut params = json!({
            "threadId": thread,
            "input": input,
            "approvalPolicy": approval::policy(self.start.mode).0,
            "approvalsReviewer": approval::reviewer(self.start.mode),
            "sandboxPolicy": approval::sandbox_policy(self.start.mode),
            "summary": "auto",
        });
        if let Some(model) = &self.start.model {
            params["model"] = json!(model);
        }
        if let Some(effort) = self.start.effort {
            params["effort"] = json!(report::effort_name(effort));
        }
        params
    }

    fn stop_subagent(&mut self, call: &str) -> Option<Value> {
        let (thread, turn) = self.subagents.running(call)?;
        Some(self.ask(
            "turn/interrupt",
            json!({ "threadId": thread, "turnId": turn }),
        ))
    }

    fn interrupt(&mut self) -> Option<Value> {
        let params = json!({ "threadId": self.thread.clone()?, "turnId": self.turn.clone()? });
        Some(self.ask("turn/interrupt", params))
    }
}

fn slash_request(message: &Message, thread: &str) -> Option<(&'static str, Value)> {
    if !message.files.is_empty() || !message.pictures.is_empty() {
        return None;
    }
    let text = message.text.trim();
    let (command, args) = text
        .split_once(char::is_whitespace)
        .map_or((text, ""), |(command, args)| (command, args.trim()));
    match command {
        "/compact" if args.is_empty() => {
            Some(("thread/compact/start", json!({ "threadId": thread })))
        }
        "/review" => Some((
            "review/start",
            json!({ "threadId": thread, "target": review_target(args), "delivery": "inline" }),
        )),
        _ => None,
    }
}

fn review_target(args: &str) -> Value {
    if args.is_empty() {
        json!({ "type": "uncommittedChanges" })
    } else if let Some(branch) = args
        .strip_prefix("--base ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        json!({ "type": "baseBranch", "branch": branch })
    } else if let Some(sha) = args
        .strip_prefix("--commit ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        json!({ "type": "commit", "sha": sha })
    } else {
        json!({ "type": "custom", "instructions": args })
    }
}

fn sending(out: Value) -> Step {
    Step {
        out: vec![out],
        ..Step::default()
    }
}

fn reporting(event: AgentEvent) -> Step {
    Step {
        events: vec![event],
        ..Step::default()
    }
}

/// The answer to a command for something Vortex does not support on Codex.
fn unsupported(command: SessionCommand) -> Option<AgentEvent> {
    match command {
        SessionCommand::RefreshSkills => Some(AgentEvent::Skills(Vec::new())),
        SessionCommand::RefreshHooks => Some(AgentEvent::Hooks(Hooks::default())),
        SessionCommand::SetSkillState { name, .. } => Some(AgentEvent::SkillStateFailed {
            name,
            error: "Vortex cannot change Codex's skills yet.".to_owned(),
        }),
        SessionCommand::EditHook(_) => Some(AgentEvent::HookEdited {
            error: Some("Vortex cannot change Codex's hooks yet.".to_owned()),
        }),
        // Codex has no recap.
        _ => None,
    }
}

/// The message as user input: its text, its pictures as data URLs, and its
/// files as mentions the model may read.
fn input(message: &Message) -> Vec<Value> {
    let mut input = vec![json!({ "type": "text", "text": message.text, "text_elements": [] })];
    for picture in &message.pictures {
        let data = base64::engine::general_purpose::STANDARD.encode(&picture.data);
        let url = format!("data:{};base64,{data}", picture.media_type);
        input.push(json!({ "type": "image", "url": url }));
    }
    for file in &message.files {
        let name = file.file_name().unwrap_or(file.as_os_str());
        input.push(json!({
            "type": "mention",
            "name": name.to_string_lossy(),
            "path": file.to_string_lossy(),
        }));
    }
    input
}
