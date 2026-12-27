//! The permission mode in force, and the ones that hold for one
//! conversation alone.

use vortex_agent::{AgentEvent, PermissionMode, SessionCommand};

use super::AgentState;

impl AgentState {
    pub fn mode(&self) -> PermissionMode {
        self.mode.unwrap_or_default()
    }

    pub fn choose_mode(&mut self, mode: PermissionMode) {
        self.before_edits_allowed = None;
        self.choices.pick_mode(mode);
    }

    /// The user let every edit through on a permission card.
    pub fn edits_allowed(&mut self) {
        self.before_edits_allowed
            .get_or_insert(self.mode.unwrap_or_default());
    }

    /// The mode for another conversation: not what was agreed to for this
    /// one alone, which is to bypass permissions, or every edit from a card.
    /// `None` has the user's own settings decide.
    pub fn mode_elsewhere(&self) -> Option<PermissionMode> {
        match self.start_mode()? {
            PermissionMode::BypassPermissions => None,
            PermissionMode::EditAutomatically => {
                (self.before_edits_allowed).or(Some(PermissionMode::EditAutomatically))
            }
            mode => Some(mode),
        }
    }

    /// Goes on in [`Self::mode_elsewhere`], as another conversation starts.
    pub fn leave_agreed_mode(&mut self) {
        let mode = self.mode_elsewhere();
        if mode == self.start_mode() {
            return;
        }
        self.mode = mode;
        match mode {
            Some(mode) => self.choose_mode(mode),
            None => self.choices.unpick_mode(),
        }
    }

    /// The mode to start a new process in, once one is known.
    pub fn start_mode(&self) -> Option<PermissionMode> {
        match (self.choices.mode(), self.mode) {
            // A plan under way goes on, as it asks before anything changes.
            (Some(PermissionMode::AskBeforeEdits), Some(PermissionMode::Plan)) => self.mode,
            (chosen, reported) => chosen.or(reported),
        }
    }

    /// The mode to go on in once the plan the user asked for is approved.
    pub fn mode_after_plan(&self) -> Option<PermissionMode> {
        self.choices.after_plan()
    }

    /// The user agreed to a plan, to have it carried out in `mode`.
    pub fn agree_to_plan(&mut self, mode: PermissionMode) {
        self.before_edits_allowed = None;
        self.choices.agree_to_plan(mode);
    }

    /// The mode a plan can go on in without a question at each edit: auto
    /// where it was made in the middle of it.
    pub fn unasked_after_plan(&self) -> PermissionMode {
        let before = self.choices.after_plan().or(self.choices.mode());
        match before {
            Some(PermissionMode::Auto) => PermissionMode::Auto,
            _ => PermissionMode::EditAutomatically,
        }
    }

    /// The mode the user chose while the agent asks before edits instead.
    pub fn lost_mode(&self) -> Option<PermissionMode> {
        (self.choices.held_mode()).filter(|_| self.mode() == PermissionMode::AskBeforeEdits)
    }

    /// Folds `event` into the user's choices, before [`Self::apply`] takes
    /// it, and returns what to ask the agent for to bring back a choice it
    /// left by itself.
    pub fn restore_choice(&mut self, event: &AgentEvent) -> Option<SessionCommand> {
        match event {
            AgentEvent::Ready(info) => self
                .choices
                .on_started_in(info.mode)
                .map(SessionCommand::SetMode),
            AgentEvent::ModeChanged(mode) => self
                .choices
                .on_mode(self.mode(), *mode)
                .map(SessionCommand::SetMode),
            AgentEvent::ModelChanged(_) => {
                self.choices.on_model();
                None
            }
            // Ultracode reports an effort of its own.
            AgentEvent::EffortChanged(effort) if !self.boosts.ultracode => {
                let supported = self.efforts().to_vec();
                self.choices
                    .on_effort(*effort, &supported)
                    .map(SessionCommand::SetEffort)
            }
            _ => None,
        }
    }
}
