//! What the chat knows about the agent itself, apart from the conversation:
//! the models it offers, the model, mode and effort in use, context usage
//! and the prompt cache. Kept across restarts so a new process starts with
//! the user's choices.

use std::{collections::HashMap, time::SystemTime};

use vortex_agent::{
    Account, AgentEvent, AgentType, ContextUsage, Effort, Limited, McpServer, ModelOption,
    PermissionMode, SessionCommand, SlashCommand, SpentTokens, Step, ToolServer, TurnOutcome,
    Usage,
};

use crate::{prompt_cache::PromptCache, spent::Spent};

mod choices;
mod menu;
mod modes;

use choices::Choices;
pub use menu::{MENU_MODES, effort_description, effort_label, mode_words, next_mode};

/// The model option that follows the user's own default.
const DEFAULT_MODEL: &str = "default";

#[derive(Default)]
pub struct AgentState {
    pub boosts: vortex_agent::Boosts,
    models: Vec<ModelOption>,
    /// The concrete model id in use, as the agent last reported it.
    model: Option<String>,
    /// The model option the user picked; passed to the next process.
    chosen_model: Option<String>,
    /// The mode in force. `None` until the agent reports it, so the first
    /// process starts in whatever mode the user's own settings say.
    mode: Option<PermissionMode>,
    /// The effort in use. `None` until the agent reports it, or while the
    /// model takes none.
    effort: Option<Effort>,
    choices: Choices,
    /// The mode before a permission card's answer let every edit through,
    /// which holds for this conversation alone.
    before_edits_allowed: Option<PermissionMode>,
    context: Option<ContextUsage>,
    cache: PromptCache,
    spent: Spent,
    account: Option<Account>,
    signed_out: bool,
    usage: Usage,
    usage_updated_at: Option<SystemTime>,
    /// Usage last known for the accounts the chat moved away from, by
    /// account id; `None` is the usual sign-in.
    left_accounts: HashMap<Option<String>, (Usage, Option<SystemTime>)>,
    commands: Vec<SlashCommand>,
    /// The kinds of subagents this session can start.
    agent_types: Vec<AgentType>,
    /// As it last listed them, Vortex's own included.
    mcp: Vec<McpServer>,
    /// What the agent set out to do in this conversation, step by step.
    steps: Vec<Step>,
    /// Vortex's tools, given to every process the chat starts.
    pub tools: Option<ToolServer>,
}

impl AgentState {
    /// Folds in `event`; `true` when something shown in the composer changed.
    pub fn apply(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::Ready(info) => {
                self.models.clone_from(&info.models);
                self.mode = Some(info.mode);
                self.account.clone_from(&info.account);
                self.signed_out = info.signed_out;
                self.commands.clone_from(&info.commands);
                self.agent_types.clone_from(&info.agent_types);
            }
            // Signed in meanwhile, outside Vortex.
            AgentEvent::TurnEnded(TurnOutcome::Completed) => {
                return std::mem::take(&mut self.signed_out);
            }
            AgentEvent::ConversationReset => self.reset_context(),
            AgentEvent::Usage(usage) => {
                self.usage = usage.over(self.usage);
                self.usage_updated_at = Some(SystemTime::now());
            }
            AgentEvent::Started { model, .. } | AgentEvent::ModelChanged(model) => {
                self.model = Some(model.clone());
            }
            AgentEvent::ModeChanged(mode) => self.mode = Some(*mode),
            AgentEvent::EffortChanged(effort) => self.effort = *effort,
            AgentEvent::ContextUsage(usage) => self.context = Some(usage.clone()),
            _ => return self.record_tokens(event) || self.apply_list(event),
        }
        true
    }

    /// A fresh list of the slash commands or models on offer, or of the
    /// agent's steps.
    fn apply_list(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::CommandsChanged(commands) => self.commands.clone_from(commands),
            AgentEvent::McpServers(servers) => self.take_mcp(servers),
            AgentEvent::Steps(steps) => self.steps.clone_from(steps),
            AgentEvent::ModelsChanged(models) => self.models.clone_from(models),
            _ => return false,
        }
        true
    }

    /// What the conversation spends, and what of it the cache holds.
    fn record_tokens(&mut self, event: &AgentEvent) -> bool {
        let spent = matches!(
            event,
            AgentEvent::PromptTokens(_)
                | AgentEvent::PastPromptTokens { .. }
                | AgentEvent::OutputTokens(_)
                | AgentEvent::SpentTokens(_)
        );
        if spent {
            self.record_cache(event);
            self.spent.record(event);
        }
        spent
    }

    /// A request that started now, or one the resumed conversation stored.
    fn record_cache(&mut self, event: &AgentEvent) {
        match event {
            AgentEvent::PromptTokens(tokens) => self.cache.record(*tokens, SystemTime::now()),
            AgentEvent::PastPromptTokens { tokens, at } => self.cache.record(*tokens, *at),
            _ => {}
        }
    }

    /// What to ask the agent for after `event`, to keep the composer and
    /// header current.
    pub fn refreshes_after(event: &AgentEvent) -> &'static [SessionCommand] {
        match event {
            // A turn may have run `/effort` or `/model`. The models the
            // agent starts with leave out some it lists when asked, so a chat
            // that never ran a turn would offer fewer than the others.
            AgentEvent::Ready(_) | AgentEvent::TurnEnded(_) => &[
                SessionCommand::RefreshContext,
                SessionCommand::RefreshUsage,
                SessionCommand::RefreshEffort,
                SessionCommand::RefreshModels,
                SessionCommand::RefreshMcp,
            ],
            AgentEvent::McpChanged => &[SessionCommand::RefreshMcp],
            // Each model has an effort of its own.
            AgentEvent::ModelChanged(_) => &[
                SessionCommand::RefreshContext,
                SessionCommand::RefreshEffort,
            ],
            // Each request of a long turn grows the context; the agent
            // already counts the new prompt when it starts.
            AgentEvent::ConversationReset | AgentEvent::PromptTokens(_) => {
                &[SessionCommand::RefreshContext]
            }
            _ => &[],
        }
    }

    /// The user's MCP servers.
    pub fn mcp(&self) -> impl Iterator<Item = &McpServer> {
        let own = self.tools.as_ref().map(|own| own.name.as_str());
        (self.mcp.iter()).filter(move |server| own != Some(server.name.as_str()))
    }

    /// A session names its servers in brief as it starts; what is known of
    /// one that stands as before is kept.
    fn take_mcp(&mut self, servers: &[McpServer]) {
        let known = std::mem::take(&mut self.mcp);
        let whole = |server: &McpServer| {
            let same = |it: &&McpServer| it.name == server.name && it.status == server.status;
            let known = known.iter().find(same).filter(|_| server.scope.is_empty());
            known.unwrap_or(server).clone()
        };
        self.mcp = servers.iter().map(whole).collect();
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn agent_types(&self) -> &[AgentType] {
        &self.agent_types
    }

    /// The slash commands the agent runs, as it last listed them.
    pub fn commands(&self) -> &[SlashCommand] {
        &self.commands
    }

    pub fn account(&self) -> Option<&Account> {
        self.account.as_ref()
    }

    /// The agent started with no sign-in at all.
    pub fn is_signed_out(&self) -> bool {
        self.signed_out
    }

    pub fn usage(&self) -> Usage {
        self.usage
    }

    /// When usage was last reported.
    pub fn usage_updated_at(&self) -> Option<SystemTime> {
        self.usage_updated_at
    }

    /// The limit in force at `now`; one whose reset time has passed is over
    /// even before the agent reports again.
    pub fn limit_at(&self, now: SystemTime) -> Option<Limited> {
        self.usage
            .limited
            .filter(|limited| limited.until.is_none_or(|until| until > now))
    }

    /// Lifts the limit once its reset time has come.
    pub fn end_limit(&mut self) {
        self.usage.limited = None;
    }

    /// Takes `usage`, reported at `updated_at` in another chat, unless this
    /// one has had a report of its own.
    pub fn recall_usage(&mut self, usage: Usage, updated_at: Option<SystemTime>) {
        let newer = match (self.usage_updated_at, updated_at) {
            (None, _) => true,
            (Some(known), Some(recalled)) => recalled > known,
            (Some(_), None) => false,
        };
        if newer {
            self.usage = usage;
            self.usage_updated_at = updated_at;
        }
    }

    /// Forgets the conversation's usage; the models and choices stay.
    pub fn reset_context(&mut self) {
        self.context = None;
        self.steps.clear();
        self.cache = PromptCache::default();
        self.spent = Spent::default();
    }

    /// What the conversation spent so far, once anything is known of it.
    pub fn spent(&self) -> Option<SpentTokens> {
        self.spent.so_far()
    }

    /// Moves from account `from` to `to`: keeps how much of `from`'s plan
    /// is spent and brings back what was last known of `to`'s. The
    /// conversation and the choices stay.
    pub fn change_account(&mut self, from: Option<String>, to: Option<&str>) {
        self.account = None;
        let left = (
            std::mem::take(&mut self.usage),
            self.usage_updated_at.take(),
        );
        self.left_accounts.insert(from, left);
        if let Some((usage, updated_at)) = self.left_accounts.remove(&to.map(str::to_owned)) {
            self.usage = usage;
            self.usage_updated_at = updated_at;
        }
    }

    /// The limit account `id` was last known to be under at `now`, if the
    /// chat moved away from it.
    pub fn left_limit_at(&self, id: &str, now: SystemTime) -> Option<Limited> {
        self.left_accounts
            .get(&Some(id.to_owned()))
            .and_then(|(usage, _)| usage.limited)
            .filter(|limited| limited.until.is_none_or(|until| until > now))
    }

    pub fn choose_model(&mut self, id: &str) {
        self.chosen_model = Some(id.to_owned());
    }

    pub fn chosen_model(&self) -> Option<&str> {
        self.chosen_model.as_deref()
    }

    pub fn effort(&self) -> Option<Effort> {
        self.effort
    }

    pub fn choose_effort(&mut self, effort: Effort) {
        self.choices.pick_effort(effort);
    }

    /// The effort the user chose here, if they did.
    pub fn chosen_effort(&self) -> Option<Effort> {
        self.choices.effort()
    }

    /// The effort to start a new process with, once one is known.
    pub fn start_effort(&self) -> Option<Effort> {
        self.choices.effort().or(self.effort)
    }

    /// Turning ultracode off goes back to the effort from before it.
    pub fn set_boosts(&mut self, boosts: vortex_agent::Boosts) {
        if boosts.ultracode && !self.boosts.ultracode {
            self.choices.hold_effort(self.effort);
        }
        self.boosts = boosts;
    }

    /// The efforts the selected model takes.
    pub fn efforts(&self) -> &[Effort] {
        self.selected_model()
            .map_or(&[], |option| option.efforts.as_slice())
    }

    pub fn prompt_cache(&self) -> &PromptCache {
        &self.cache
    }

    pub fn models(&self) -> &[ModelOption] {
        &self.models
    }

    /// The option the composer shows as selected. The model the agent
    /// reports wins over the user's pick: the agent may refuse or replace a
    /// model the plan does not include. The pick shows when it resolves to
    /// that model, else a named model (not the "default" alias) that does.
    /// Before the agent names one, the pick or the default shows.
    pub fn selected_model(&self) -> Option<&ModelOption> {
        let by_id = |id: &str| self.models.iter().find(|option| option.id == id);
        let chosen = self.chosen_model.as_deref().and_then(by_id);
        let Some(model) = self.model.as_deref() else {
            return chosen.or_else(|| by_id(DEFAULT_MODEL));
        };
        if let Some(chosen) = chosen.filter(|option| option.resolved == model) {
            return Some(chosen);
        }
        let resolves = |option: &&ModelOption| option.resolved == model;
        let named = self
            .models
            .iter()
            .filter(|option| option.id != DEFAULT_MODEL)
            .find(resolves);
        named.or_else(|| self.models.iter().find(resolves))
    }

    pub fn model_label(&self) -> Option<String> {
        self.selected_model()
            .map(|option| option.name.clone())
            .or_else(|| self.model.clone())
    }

    /// Whole percent of the context window in use: the agent's own figure,
    /// so Vortex and the CLI agree; else worked out, rounded up so any use
    /// shows as at least 1%.
    pub fn context_percent(&self) -> Option<u64> {
        let usage = self.context.as_ref()?;
        usage.percent.or_else(|| {
            (usage.max_tokens > 0).then(|| (usage.used_tokens * 100).div_ceil(usage.max_tokens))
        })
    }

    pub fn context(&self) -> Option<&ContextUsage> {
        self.context.as_ref()
    }
}

/// `15.3k` / `1M` style token counts.
pub fn tokens(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => compact(count, 1_000, "k"),
        _ => compact(count, 1_000_000, "M"),
    }
}

fn compact(count: u64, unit: u64, suffix: &str) -> String {
    let tenths = count * 10 / unit;
    if tenths.is_multiple_of(10) {
        format!("{}{suffix}", tenths / 10)
    } else {
        format!("{}.{}{suffix}", tenths / 10, tenths % 10)
    }
}

#[cfg(test)]
mod tests;
