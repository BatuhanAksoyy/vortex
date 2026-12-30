//! Agent-neutral session model. Each backend (`vortex-agent-claude`,
//! `vortex-agent-codex`) translates its own protocol into these types, so the UI
//! never sees protocol details.

mod agent_types;
mod command;
mod effort;
mod event;
mod features;
mod harness_settings;
mod hooks;
mod install;
mod mcp;
mod message;
mod one_shot;
mod past;
mod permission;
mod program;
mod provider;
mod retry;
mod running;
mod setup;
mod skills;
mod steps;
mod subagent;
mod tool_call;
mod tools;
mod usage;

pub use agent_types::{AgentType, OwnTypes, TypeSource};
pub use command::{PermissionMode, SessionCommand};
pub use effort::{Effort, PromptTokens, SpentTokens};
pub use event::{AgentEvent, Compaction, Scheduled, TurnOutcome};
pub use features::{Boosts, Features, Refusals, Steering};
pub use harness_settings::{FieldKind, HarnessField, HarnessSettings, scalars, set_at, value_at};
pub use hooks::{Hook, HookEdit, HookEvent, HookScope, Hooks, StoredHook};
pub use install::{Cli, Install, Method, is_newer, parse_version};
pub use mcp::{McpChange, McpServer, McpStatus};
pub use message::{Message, Picture, as_written, aside};
pub use one_shot::OneShot;
pub use past::{Deletion, FoundSession, Lifespan, PastMessage, PastSession, snippet};
pub use permission::{
    Decision, PermissionRequest, Question, QuestionOption, Remember, RuleScope, StandingRule,
};
pub use program::Program;
pub use provider::Provider;
pub use retry::{Retry, RetryCause};
pub use running::{Unreached, fetch, piped_script};
pub use setup::{install, install_command, is_installed, on_path};
pub use skills::{Skill, SkillLock, SkillState};
pub use steps::{Step, StepState};
pub use subagent::{SubagentChange, SubagentEnd, SubagentEvent, SubagentUsage};
pub use tool_call::{Hunk, ToolCall};
pub use tools::ToolServer;
pub use usage::{ContextCategory, ContextKind, ContextUsage, Limited, Usage, UsageWindow};

use serde_json::Value;
use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
};

/// Set by a parent Claude Code process. Inherited, they make a spawned CLI
/// behave as a nested session of whatever terminal launched Vortex, so no
/// backend passes them on.
pub const PARENT_SESSION_VARS: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_PID",
    "CLAUDE_EFFORT",
    "AI_AGENT",
];

/// Where and how to start a session.
#[derive(Clone, Debug)]
pub struct SessionSpec {
    pub cwd: PathBuf,
    /// Extra environment, e.g. the account's config directory.
    pub env: Vec<(String, String)>,
    /// Model id or alias to start with; `None` keeps the agent's default.
    pub model: Option<String>,
    /// Permission mode to start in; `None` keeps the agent's default.
    pub mode: Option<PermissionMode>,
    /// Effort to start with; `None` keeps the agent's default.
    pub effort: Option<Effort>,
    pub boosts: Boosts,
    /// A session to continue, by the id `AgentEvent::Started` reported;
    /// `None` starts a new conversation.
    pub resume: Option<String>,
    /// Continues `resume` as a new conversation of its own, leaving the
    /// stored one as it was.
    pub fork: bool,
    /// Vortex's tools; the agent uses them without asking, Vortex asks instead.
    pub tools: Option<ToolServer>,
    /// The conversation so far, as another harness held it, for a new
    /// conversation that continues it; given to the agent as instructions.
    pub handoff: Option<String>,
}

pub trait AgentBackend {
    /// The harness's name in the settings, such as `claude`.
    fn name(&self) -> &'static str;

    fn spawn(&self, spec: SessionSpec) -> anyhow::Result<Session>;

    /// Signs an account in to the credential store `env` points at. The user
    /// finishes in the browser, on the page `SignIn::url` hands out.
    fn sign_in(&self, env: Vec<(String, String)>) -> anyhow::Result<SignIn>;

    /// The conversations the agent stored for `cwd`, most recently active
    /// first. Reads files; poll it on a background executor.
    fn past_sessions(&self, cwd: &Path) -> Pending<Vec<PastSession>>;

    /// The messages of stored conversation `session_id`, oldest first, as a
    /// reopened chat shows them.
    fn past_messages(&self, cwd: &Path, session_id: &str) -> Pending<Vec<PastMessage>>;

    /// The conversations stored for `cwd` in which `words` were said, by the
    /// user or the agent; none for a harness that cannot be searched.
    fn search_sessions(&self, _cwd: &Path, _words: &str) -> Pending<Vec<FoundSession>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// The file that holds `skill` for a session in `cwd`; `None` where
    /// Vortex does not know it.
    fn skill_file(&self, _cwd: &Path, _skill: &Skill) -> Option<PathBuf> {
        None
    }

    /// The kinds of subagents with files of their own that a session in
    /// `cwd` finds.
    fn own_agent_types(&self, _cwd: &Path) -> Pending<OwnTypes> {
        Box::pin(async { Ok(OwnTypes::default()) })
    }

    /// Has the kind of subagent in `file` run on `model`, or with `None` on
    /// the chat's own, in sessions started from now on.
    fn set_type_model(&self, file: PathBuf, model: Option<String>) -> Pending<()> {
        drop((file, model));
        Box::pin(async { anyhow::bail!("this agent has no types Vortex can change") })
    }

    /// Makes the file of a new kind of subagent called `name` for the
    /// project of `cwd`; an error is worded for the user.
    fn new_agent_type(&self, _cwd: &Path, _name: &str) -> anyhow::Result<PathBuf> {
        anyhow::bail!("This agent has no types of the user's own.")
    }

    /// Deletes stored conversation `session_id`; `None` for a harness that
    /// keeps every one.
    fn delete_session(&self, _cwd: &Path, _session_id: &str) -> Option<Deletion> {
        None
    }

    /// How long the harness keeps a conversation of `cwd` that is not used;
    /// `None` when it keeps them all, or does not say.
    fn session_lifespan(&self, _cwd: &Path) -> Pending<Option<Lifespan>> {
        Box::pin(async { Ok(None) })
    }

    /// Whether Vortex can add a separate sign-in for this harness.
    fn supports_accounts(&self) -> bool {
        true
    }

    /// Whether the harness tells how much of a plan's limits is spent.
    fn reports_usage(&self) -> bool {
        true
    }

    /// For a harness that keeps its own accounts and signs them in only at
    /// its terminal: the shell command that does it.
    fn sign_in_command(&self) -> Option<String> {
        None
    }

    /// The sign-ins through the browser a harness that keeps its own accounts
    /// offers; none for one that does not.
    fn providers(&self) -> Pending<Vec<Provider>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Signs in through the browser to `provider`, in the harness's own
    /// store of accounts.
    fn connect_provider(&self, _: Provider) -> anyhow::Result<SignIn> {
        anyhow::bail!("This harness signs accounts in itself")
    }

    /// Whether the harness exposes this permission mode.
    fn supports_mode(&self, _mode: PermissionMode) -> bool {
        true
    }

    /// What the harness calls `mode` and what it does in it, where that is
    /// not what the mode is for the others.
    fn mode_words(&self, _mode: PermissionMode) -> Option<(&'static str, &'static str)> {
        None
    }

    /// Whether a model may offer effort levels while using its own default.
    fn shows_default_effort(&self) -> bool {
        false
    }

    /// What of Vortex's session features the harness has; a chat hides the
    /// rest rather than show them empty.
    fn features(&self) -> Features {
        Features::ALL
    }

    /// `text`, sent while a turn runs, worded so the agent runs it in a
    /// background subagent and carries on; see [`aside`].
    fn aside(&self, text: &str) -> String {
        aside("start a subagent with the task below", text)
    }

    /// One answer to `ask.prompt`, from a model run for it alone, with no
    /// tools; for Vortex's own small jobs, such as a commit message.
    fn ask_once(&self, ask: OneShot) -> Pending<String> {
        drop(ask);
        Box::pin(async { anyhow::bail!("this agent cannot be asked for a single answer") })
    }

    /// The plan usage of the account `env` signs in with, from a process
    /// started for it alone rather than from a session.
    fn ask_usage(&self, env: Vec<(String, String)>) -> Pending<Usage> {
        drop(env);
        Box::pin(async { anyhow::bail!("this agent cannot be asked for usage on its own") })
    }

    /// The harness's own settings in effect for `cwd`, as it reports them;
    /// none for one that reports nothing.
    fn harness_settings(&self, _cwd: &Path) -> Pending<HarnessSettings> {
        Box::pin(async { Ok(HarnessSettings::default()) })
    }

    /// The file the user sets the harness up in, for one that cannot say
    /// what its settings are.
    fn settings_file(&self) -> Option<PathBuf> {
        None
    }

    /// Sets dotted `key` in the user's own settings file of the harness,
    /// or with `None` takes it out. New sessions go by it.
    fn set_harness_setting(&self, _cwd: &Path, key: String, value: Option<Value>) -> Pending<()> {
        drop((key, value));
        Box::pin(async { anyhow::bail!("this agent has no settings Vortex can change") })
    }

    /// Takes a rule of [`HarnessSettings::allowed`] out of the file that
    /// holds it, so the agent asks again about what it let through.
    fn forget_rule(&self, _cwd: &Path, rule: StandingRule) -> Pending<()> {
        drop(rule);
        Box::pin(async { anyhow::bail!("this agent keeps no rules Vortex can change") })
    }
}

/// Work a backend hands out to be polled, typically on a background executor.
pub type Pending<T> = Pin<Box<dyn Future<Output = anyhow::Result<T>> + Send>>;

/// A sign-in in progress. Dropping `done` cancels it.
pub struct SignIn {
    /// The page to sign in on, sent once the agent has it.
    pub url: async_channel::Receiver<String>,
    /// Ends with the account signed in; the owner must poll it.
    pub done: Pending<Account>,
}

/// A running session. The owner must poll `driver` (typically on a
/// background executor); dropping `commands` ends the session.
pub struct Session {
    /// The agent's own process, when it runs as one.
    pub pid: Option<u32>,
    pub events: async_channel::Receiver<AgentEvent>,
    pub commands: async_channel::Sender<SessionCommand>,
    pub driver: Pin<Box<dyn Future<Output = ()> + Send>>,
}

/// A model the agent offers, as it names and describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelOption {
    /// Whether the model has a fast mode.
    pub fast: bool,
    /// What to pass to [`SessionCommand::SetModel`], e.g. `sonnet`.
    pub id: String,
    /// The concrete model the id currently means.
    pub resolved: String,
    pub name: String,
    pub description: String,
    /// The efforts the model takes, lowest first; empty when it takes none.
    pub efforts: Vec<Effort>,
}

/// What the agent reports once it is ready, before any turn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInfo {
    pub models: Vec<ModelOption>,
    pub mode: PermissionMode,
    pub account: Option<Account>,
    /// The agent says that it has no sign-in, so no message would be
    /// answered.
    pub signed_out: bool,
    pub commands: Vec<SlashCommand>,
    /// The kinds of subagents it can start, those of its own too.
    pub agent_types: Vec<AgentType>,
}

/// A command the agent runs itself when a message starts with `/name`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlashCommand {
    pub name: String,
    pub description: String,
    /// What may follow the name, e.g. `<optional instructions>`; empty when
    /// the command takes nothing.
    pub argument_hint: String,
    /// Other names that run the same command.
    pub aliases: Vec<String>,
}

/// The account the agent is signed in with. Fields the agent leaves out are
/// empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub email: String,
    pub organization: String,
    /// The subscription, e.g. "Claude Pro".
    pub plan: String,
}

/// One streamed content block: consecutive deltas append to the same entry.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BlockKey {
    pub message_id: String,
    pub index: u64,
}
