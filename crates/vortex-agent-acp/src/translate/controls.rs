use serde_json::{Value, json};
use vortex_agent::{AgentEvent, Effort, PermissionMode, SessionInfo};

use super::{Asked, Step, Translator};
use crate::updates;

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
            Asked::Steer | Asked::Prompt => Step::default(),
        }
    }

    fn session_ready(&mut self, result: &Value) -> Step {
        let Some(id) = result["sessionId"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| self.start.resume.clone())
        else {
            return Step {
                exit: Some("OpenCode returned no session ID".to_owned()),
                ..Step::default()
            };
        };
        self.session = Some(id.clone());
        let options = result["configOptions"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        self.models = updates::models(options);
        self.effort = updates::effort(options);
        let model = updates::current(options, "model").unwrap_or_default();
        let mut step = Step {
            events: vec![
                AgentEvent::Started {
                    session_id: id,
                    model: model.clone(),
                    cli_version: self.version.clone(),
                },
                AgentEvent::Ready(SessionInfo {
                    models: self.models.clone(),
                    mode: reported_mode(options),
                    account: None,
                    commands: Vec::new(),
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
        let mode = reported_mode(options);
        if (mode == PermissionMode::Plan) != (self.start.mode == PermissionMode::Plan) {
            step.out
                .extend(self.set_mode(self.start.mode, Asked::InitialMode(self.start.mode)));
        }
        step
    }

    fn model_changed(&mut self, requested: String, result: &Value) -> Step {
        let options = updates::array(&result["configOptions"]);
        let model = updates::current(options, "model").unwrap_or(requested);
        self.models = updates::models(options);
        self.effort = updates::effort(options);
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
        self.effort = updates::effort(updates::array(&result["configOptions"]));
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
        let session = self.session.clone()?;
        let params = json!({ "sessionId": session, "configId": "effort", "value": effort });
        Some(self.ask("session/set_config_option", params, Asked::Effort))
    }

    /// The agent has a plan mode and a mode that works; how much the latter
    /// asks first is Vortex's to answer (`allows_unasked`).
    pub(super) fn set_mode(&mut self, mode: PermissionMode, asked: Asked) -> Option<Value> {
        let session = self.session.clone()?;
        let value = match mode {
            PermissionMode::Plan => "plan",
            _ => "build",
        };
        let params = json!({ "sessionId": session, "configId": "mode", "value": value });
        Some(self.ask("session/set_config_option", params, asked))
    }
}

fn reported_mode(options: &[Value]) -> PermissionMode {
    if updates::current(options, "mode").as_deref() == Some("plan") {
        PermissionMode::Plan
    } else {
        PermissionMode::AskBeforeEdits
    }
}
