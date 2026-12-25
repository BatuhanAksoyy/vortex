//! What a paired phone may change of the chat: its model, effort, mode and
//! account, stopping the turn, and answering the agent's questions. The
//! phone is shown lists, but what it sends is checked against the chat's own
//! lists again here: nothing it names is taken on trust, and bypassing
//! permissions is never offered nor accepted.

use gpui_kit::{Context, Window};
use vortex_agent::{AgentBackend, Decision, Effort, PermissionMode, PermissionRequest};

use super::ChatView;
use crate::{
    agent_setup::AgentSetup,
    agent_state::{self, MENU_MODES},
    backends::Backends,
    transcript::Status,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteChoice {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteModel {
    pub id: String,
    pub name: String,
    pub description: String,
    pub efforts: Vec<RemoteChoice>,
}

/// A harness a new chat may run on, with the accounts added for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteHarness {
    pub id: String,
    pub name: String,
    pub accounts: Vec<RemoteChoice>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteControls {
    pub harness: String,
    pub model: String,
    pub models: Vec<RemoteModel>,
    pub effort: String,
    pub mode: String,
    /// The mode's name, also when it is not one of `modes`.
    pub mode_name: String,
    /// Whether nothing is asked in the mode.
    pub unasked: bool,
    pub modes: Vec<RemoteChoice>,
    pub account: String,
    pub accounts: Vec<RemoteChoice>,
    pub running: bool,
    /// What the desktop's working row says while a turn runs, without its
    /// ellipsis; empty when nothing runs.
    pub working: String,
    /// When the running turn began, in milliseconds since the Unix epoch;
    /// 0 when nothing runs. The phone counts the turn's time from it.
    pub started_at: u64,
    pub harnesses: Vec<RemoteHarness>,
    /// What stops messages while a usage limit is reached; empty otherwise.
    pub limit: String,
    /// When that limit opens, while it is known.
    pub limit_opens_at: Option<std::time::SystemTime>,
    /// Whether the limit cut a turn off that could go on then.
    pub is_cut_off: bool,
    /// The messages waiting for the turn to end, each named by its text.
    pub waiting: Vec<RemoteChoice>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteQuestion {
    pub header: String,
    pub text: String,
    pub multi_select: bool,
    pub options: Vec<RemoteChoice>,
}

impl ChatView {
    /// The words of the working row, as the desktop shows them for this turn.
    fn working_words(&self) -> String {
        if self.status() != Status::Running {
            return String::new();
        }
        self.doing().words().to_owned()
    }

    /// When the running turn began, in milliseconds since the epoch.
    fn started_at(&self) -> u64 {
        self.transcript
            .running_since()
            .and_then(|began| began.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0))
    }
}

/// An effort's id: the name the agent protocol gives it.
fn effort_id(effort: Effort) -> String {
    serde_json::to_value(effort)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn mode_id(mode: PermissionMode) -> String {
    format!("{mode:?}")
}

/// The questions of `request`, as the phone shows them.
pub(super) fn questions(request: &PermissionRequest) -> Vec<RemoteQuestion> {
    request
        .questions
        .iter()
        .map(|question| RemoteQuestion {
            header: question.header.clone(),
            text: question.text.clone(),
            multi_select: question.multi_select,
            options: question
                .options
                .iter()
                .map(|option| RemoteChoice {
                    id: option.label.clone(),
                    name: option.label.clone(),
                    description: option.description.clone(),
                })
                .collect(),
        })
        .collect()
}

impl ChatView {
    /// What the chat is set to and may be set to. A list the agent has not
    /// sent yet (models before it is ready) is left empty.
    #[must_use]
    pub fn remote_controls(&self, cx: &gpui_kit::App) -> RemoteControls {
        let models = self
            .agent
            .models()
            .iter()
            .map(|model| RemoteModel {
                id: model.id.clone(),
                name: model.name.clone(),
                description: model.description.clone(),
                efforts: model.efforts.iter().copied().map(effort_choice).collect(),
            })
            .collect();
        let accounts = self.accounts.read(cx);
        let own = self.backend.name();
        RemoteControls {
            harness: own.to_owned(),
            model: self
                .agent
                .selected_model()
                .map_or_else(String::new, |model| model.id.clone()),
            models,
            effort: self.agent.effort().map_or_else(String::new, effort_id),
            mode: mode_id(self.mode()),
            mode_name: agent_state::mode_words(self.backend.as_ref(), self.mode())
                .0
                .to_owned(),
            unasked: self.mode() == PermissionMode::BypassPermissions,
            modes: (MENU_MODES.into_iter())
                .filter(|mode| self.backend.supports_mode(*mode))
                .map(|mode| mode_choice(self.backend.as_ref(), mode))
                .collect(),
            account: self.account.clone().unwrap_or_default(),
            accounts: own_choices(accounts, own),
            running: self.status() == Status::Running,
            working: self.working_words(),
            started_at: self.started_at(),
            limit: self.remote_limit(),
            limit_opens_at: self.limit_opens_at(),
            is_cut_off: self.is_cut_off(),
            waiting: self.remote_waiting(),
            harnesses: self
                .offered_agents(cx)
                .into_iter()
                .map(|agent| harness(accounts, agent))
                .collect(),
        }
    }

    /// Switches the model, if it is one the chat offers.
    pub fn remote_set_model(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if !self.agent.models().iter().any(|model| model.id == id) {
            return Err("That model is not one this session offers.".to_owned());
        }
        self.set_model(id, cx);
        Ok(())
    }

    /// Sets the effort, if the model in use takes it.
    pub fn remote_set_effort(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let effort = self
            .agent
            .efforts()
            .iter()
            .copied()
            .find(|effort| effort_id(*effort) == id)
            .ok_or("This model does not take that effort.")?;
        self.set_effort(effort, cx);
        Ok(())
    }

    /// Sets the mode, if it is one the menu offers: never bypassing permissions.
    pub fn remote_set_mode(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let mode = MENU_MODES
            .into_iter()
            .find(|mode| mode_id(*mode) == id)
            .ok_or("That permission mode cannot be set from a phone.")?;
        self.set_mode(mode, cx);
        Ok(())
    }

    /// Moves the chat to an account added for `harness` (empty is the
    /// chat's own), between turns. Another harness continues the chat as
    /// the desktop's account menu does: it is told the conversation so far
    /// and starts one of its own. `id` empty is that harness's usual sign-in.
    pub fn remote_set_account(
        &mut self,
        harness: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let own = self.backend.name();
        let agent = if harness.is_empty() { own } else { harness };
        if agent != own && !self.offered_agents(cx).contains(&agent) {
            return Err("Vortex does not offer that harness for this session.".to_owned());
        }
        let added = self
            .accounts
            .read(cx)
            .added_for(agent)
            .any(|account| account.id == id);
        if !added && !id.is_empty() {
            return Err("That account is not one added for that harness.".to_owned());
        }
        if self.status() == Status::Running {
            return Err(
                "Wait for the turn to end, or stop it, before changing the account.".to_owned(),
            );
        }
        let id = (!id.is_empty()).then(|| id.to_owned());
        self.pick_account(agent, id, window, cx);
        Ok(())
    }

    /// Stops the turn that is running.
    pub fn remote_stop(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.status() != Status::Running {
            return Err("Nothing is running.".to_owned());
        }
        self.interrupt(window, cx);
        Ok(())
    }

    /// Answers the questions of `request`, one answer for each in order.
    pub fn remote_answer_questions(
        &mut self,
        request: &str,
        answers: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let asked = self
            .transcript
            .pending_permission()
            .filter(|pending| pending.id == request && !pending.questions.is_empty())
            .map(|pending| pending.questions.len());
        let Some(count) = asked else {
            return Err("That question is no longer waiting.".to_owned());
        };
        if answers.len() != count || answers.iter().any(|answer| answer.trim().is_empty()) {
            return Err("Every question needs an answer.".to_owned());
        }
        self.answer(request, Decision::Answer(answers), window, cx);
        Ok(())
    }
}

fn effort_choice(effort: Effort) -> RemoteChoice {
    RemoteChoice {
        id: effort_id(effort),
        name: agent_state::effort_label(effort).to_owned(),
        description: agent_state::effort_description(effort).to_owned(),
    }
}

fn mode_choice(backend: &dyn AgentBackend, mode: PermissionMode) -> RemoteChoice {
    let (name, description) = agent_state::mode_words(backend, mode);
    RemoteChoice {
        id: mode_id(mode),
        name: name.to_owned(),
        description: description.to_owned(),
    }
}

/// The harnesses a chat may start on where none is open yet.
#[must_use]
pub fn harnesses(
    backends: &Backends,
    accounts: &vortex_accounts::Accounts,
    cx: &gpui_kit::App,
) -> Vec<RemoteHarness> {
    backends
        .iter()
        .map(|backend| backend.name())
        .filter(|agent| !AgentSetup::is_missing(agent, cx))
        .map(|agent| harness(accounts, agent))
        .collect()
}

fn harness(accounts: &vortex_accounts::Accounts, agent: &str) -> RemoteHarness {
    RemoteHarness {
        id: agent.to_owned(),
        name: crate::agent_title(agent).to_owned(),
        accounts: account_choices(accounts, agent),
    }
}

/// The accounts the chat may move between: the harness's usual sign-in too,
/// once there is another.
fn own_choices(accounts: &vortex_accounts::Accounts, agent: &str) -> Vec<RemoteChoice> {
    let added = account_choices(accounts, agent);
    if added.is_empty() {
        return added;
    }
    let usual = accounts.usual(agent);
    let usual = RemoteChoice {
        id: String::new(),
        name: usual.map_or_else(|| "Default sign-in".to_owned(), |usual| usual.email.clone()),
        description: usual.map_or_else(String::new, |_| "Default sign-in".to_owned()),
    };
    std::iter::once(usual).chain(added).collect()
}

fn account_choices(accounts: &vortex_accounts::Accounts, agent: &str) -> Vec<RemoteChoice> {
    accounts
        .added_for(agent)
        .map(|account| RemoteChoice {
            id: account.id.clone(),
            name: account.email.clone(),
            description: account.plan.clone(),
        })
        .collect()
}
