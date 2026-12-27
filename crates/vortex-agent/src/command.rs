//! What Vortex asks of a running session.

#[cfg(doc)]
use crate::AgentEvent;
use crate::{Decision, Effort, HookEdit, McpChange, Message, SkillState};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionCommand {
    /// Starts the next turn; the chat sends it only between turns.
    Send(Message),
    /// Joins the running turn at the agent's next step, or starts a turn
    /// when none runs.
    Steer(Message),
    Permission {
        request_id: String,
        decision: Decision,
    },
    Interrupt,
    /// Stops the subagent that tool call started, and those below it.
    StopSubagent(String),
    /// Asks for an [`AgentEvent::Recap`], as no turn of the conversation.
    /// None comes when the user turned recaps off in the agent.
    Recap,
    /// Switches the model for the following turns.
    SetModel(String),
    SetMode(PermissionMode),
    /// Sets the effort for the following turns; an
    /// [`AgentEvent::EffortChanged`] or [`AgentEvent::CommandFailed`] follows.
    SetEffort(Effort),
    /// Asks for a fresh [`AgentEvent::EffortChanged`].
    RefreshEffort,
    /// Asks for a fresh [`AgentEvent::ContextUsage`].
    RefreshContext,
    /// Asks for a fresh [`AgentEvent::Usage`].
    RefreshUsage,
    /// Asks for a fresh [`AgentEvent::ModelsChanged`].
    RefreshModels,
    /// Asks for a fresh [`AgentEvent::Skills`].
    RefreshSkills,
    /// Saves how the skill named `name` is offered; a fresh
    /// [`AgentEvent::Skills`] or an [`AgentEvent::SkillStateFailed`] follows.
    SetSkillState {
        name: String,
        state: SkillState,
    },
    /// Asks for a fresh [`AgentEvent::McpServers`].
    RefreshMcp,
    /// Changes how an MCP server stands; an [`AgentEvent::McpChanged`]
    /// follows, also when it could not be done.
    ChangeMcp {
        name: String,
        change: McpChange,
    },
    /// Asks for a fresh [`AgentEvent::Hooks`].
    RefreshHooks,
    /// Adds or removes a hook in its settings file; an
    /// [`AgentEvent::HookEdited`] follows.
    EditHook(HookEdit),
}

/// How much the agent may do without asking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Asks before edits and most commands.
    #[default]
    AskBeforeEdits,
    EditAutomatically,
    /// Plans without changing anything until the plan is approved.
    Plan,
    /// A classifier approves most actions instead of asking.
    Auto,
    /// Denies whatever is not pre-approved instead of asking.
    DontAsk,
    BypassPermissions,
}
