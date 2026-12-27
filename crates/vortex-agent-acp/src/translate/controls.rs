use serde_json::{Value, json};
use vortex_agent::{AgentEvent, Effort, PermissionMode, SessionInfo};

use super::{Asked, Step, Translator};
use crate::{content, updates};

impl Translator {
    pub(super) fn control_answer(&mut self, asked: Asked, result: &Value) -> Step {
        match asked {
            Asked::Initialize => self.initialized(result),
            Asked::Session => self.session_ready(result),
            Asked::Model(model) => self.model_changed(model, result),
            Asked::Effort => self.effort_changed(result),
            Asked::Mode(mode) | Asked::InitialMode(mode) => {
                Step::event(AgentEvent::ModeChanged(mode))
            }
            // No turn runs that could take it.
            Asked::Steer(message) if result["outcome"] == "promptRequired" => {
                self.send_after(message)
            }
            Asked::Steer(_) | Asked::Prompt => Step::default(),
        }
    }

    fn session_ready(&mut self, result: &Value) -> Step {
        let Some(id) = result["sessionId"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| self.start.resume.clone())
        else {
            return Step {
                exit: Some(format!(
                    "{} returned no session ID",
                    self.start.agent.title()
                )),
                ..Step::default()
            };
        };
        self.session = Some(id.clone());
        let options = result["configOptions"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let agent = self.start.agent;
        self.models = updates::models(agent, options);
        self.effort = updates::effort(agent, options);
        let model = updates::current(options, "model").unwrap_or_default();
        self.model.clone_from(&model);
        // The pick, which may have come while the agent was still starting.
        let mode = self.approval;
        let reported = agent.mode_of(updates::current(options, "mode").as_deref());
        // OpenCode has one name for asking and for bypassing.
        let runs_pick = reported == agent.mode_of(Some(agent.mode_value(mode)));
        let mut step = Step {
            events: vec![
                AgentEvent::Started {
                    session_id: id,
                    model: model.clone(),
                    cli_version: self.version.clone(),
                },
                AgentEvent::Ready(SessionInfo {
                    models: self.models.clone(),
                    mode: if runs_pick { mode } else { reported },
                    account: None,
                    signed_out: false,
                    commands: Vec::new(),
                    ..SessionInfo::default()
                }),
                AgentEvent::EffortChanged(self.effort),
            ],
            ..Step::default()
        };
        if let Some(wanted) = self.start.model.clone().filter(|wanted| *wanted != model) {
            step.out.extend(self.set_model(wanted));
        } else {
            step.out.extend(self.initial_effort(&model));
        }
        if !runs_pick {
            step.out
                .extend(self.set_mode(mode, Asked::InitialMode(mode)));
        }
        step
    }

    fn model_changed(&mut self, requested: String, result: &Value) -> Step {
        let options = content::array(&result["configOptions"]);
        let model = updates::current(options, "model").unwrap_or(requested);
        self.model.clone_from(&model);
        self.models = updates::models(self.start.agent, options);
        self.effort = updates::effort(self.start.agent, options);
        Step {
            events: vec![
                AgentEvent::ModelChanged(model.clone()),
                AgentEvent::ModelsChanged(self.models.clone()),
                AgentEvent::EffortChanged(self.effort),
            ],
            out: self.initial_effort(&model).into_iter().collect(),
            ..Step::default()
        }
    }

    fn initial_effort(&mut self, model: &str) -> Option<Value> {
        let effort = self.start.effort.take()?;
        let supported = self
            .models
            .iter()
            .any(|option| option.id == model && option.efforts.contains(&effort));
        if !supported || self.effort == Some(effort) {
            return None;
        }
        self.set_effort(effort)
    }

    fn effort_changed(&mut self, result: &Value) -> Step {
        let options = content::array(&result["configOptions"]);
        self.effort = updates::effort(self.start.agent, options);
        Step::event(AgentEvent::EffortChanged(self.effort))
    }

    pub(super) fn set_model(&mut self, model: String) -> Option<Value> {
        let Some(session) = self.session.clone() else {
            // Picked while the agent is still starting: `session_ready`
            // applies it, else the pick would be lost and the old model stay.
            self.start.model = Some(model);
            return None;
        };
        let params = json!({ "sessionId": session, "configId": "model", "value": model });
        Some(self.ask("session/set_config_option", params, Asked::Model(model)))
    }

    pub(super) fn set_effort(&mut self, effort: Effort) -> Option<Value> {
        let Some(session) = self.session.clone() else {
            // As for a model picked this early.
            self.start.effort = Some(effort);
            return None;
        };
        let option = self.start.agent.effort_option();
        let params = json!({ "sessionId": session, "configId": option, "value": effort });
        Some(self.ask("session/set_config_option", params, Asked::Effort))
    }

    /// The agent has a plan mode and a mode that works; how much the latter
    /// asks first is Vortex's to answer (`allows_unasked`).
    pub(super) fn set_mode(&mut self, mode: PermissionMode, asked: Asked) -> Option<Value> {
        let session = self.session.clone()?;
        let value = self.start.agent.mode_value(mode);
        let params = json!({ "sessionId": session, "configId": "mode", "value": value });
        Some(self.ask("session/set_config_option", params, asked))
    }
}
