//! Asking the user before a tool runs, and the rules that answer for them.

use serde_json::Value;

use crate::HookScope;

#[derive(Clone, Debug, PartialEq)]
pub struct PermissionRequest {
    pub id: String,
    pub tool: String,
    /// The tool's own arguments; for several files changed at once,
    /// `changes`, each a tool's arguments with its name under `tool`.
    pub input: Value,
    pub description: Option<String>,
    pub remember: Option<Remember>,
    /// Set when the agent asks the user questions rather than for
    /// permission; answered with [`Decision::Answer`].
    pub questions: Vec<Question>,
    /// The call that started the subagent asking; `None` for the main agent.
    pub subagent: Option<String>,
}

impl PermissionRequest {
    /// Whether [`Decision::AllowExactly`] can answer it: the command could
    /// be read as a rule for others where it holds a `*`.
    #[must_use]
    pub fn takes_exact_rule(&self) -> bool {
        matches!(self.remember, Some(Remember::Rules(_)))
            && self.tool == "Bash"
            && (self.input["command"].as_str()).is_some_and(|command| !command.contains('*'))
    }

    /// Whether it asks the user to agree to a plan, which every agent does
    /// by the name of Claude's tool.
    #[must_use]
    pub fn is_plan(&self) -> bool {
        self.tool == "ExitPlanMode"
    }
}

/// A question the agent asks, with options to choose from. The user may
/// also answer in their own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    /// A short label for the question, e.g. "Color".
    pub header: String,
    pub options: Vec<QuestionOption>,
    /// Whether several options may be chosen.
    pub multi_select: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionOption {
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Allow, and stop asking for calls like this one (see [`Remember`])
    /// for as long and as widely as `RuleScope` says.
    AllowAlways(RuleScope),
    /// Allow, and stop asking for this very command alone, where
    /// `AllowAlways` would let through more than it. For [`Remember::Rules`].
    AllowExactly(RuleScope),
    /// Deny; `feedback` tells the agent what to do instead.
    Deny {
        feedback: Option<String>,
    },
    /// Answer the request's [`questions`](PermissionRequest::questions): one
    /// answer each, in order. Several choices are joined with ", ".
    Answer(Vec<String>),
}

/// What [`Decision::AllowAlways`] would remember, when the agent offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remember {
    /// Permission rules for this kind of call, as the agent writes them,
    /// e.g. `Bash(npm test:*)`.
    Rules(Vec<String>),
    /// Rules the agent keeps for every project, and has no other kind of.
    RulesEverywhere(Vec<String>),
    /// Nothing asked about like this again until the agent process ends.
    Session,
    /// Save the tool’s proposed permission for this project.
    ProjectRule,
    /// Accept file edits without asking for the rest of the session.
    AcceptEdits,
}

/// A rule that lets calls through unasked from then on, as a settings file
/// of the agent holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StandingRule {
    /// As the agent writes it, e.g. `Bash(npm test:*)`.
    pub rule: String,
    /// Which of the user's files holds it; `None` for one that only an
    /// administrator changes.
    pub kept_in: Option<HookScope>,
}

/// How long and how widely an "allow always" answer applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleScope {
    /// Until the agent process ends.
    Session,
    /// In this project, kept in the user's own project settings rather than
    /// the ones shared with the repository.
    Project,
    /// In every project.
    User,
}
