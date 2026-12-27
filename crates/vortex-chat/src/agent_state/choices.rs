//! The mode and effort the user chose, kept apart from what the agent
//! reports: the agent may leave them by itself, and a new process has to
//! start with them again.

use vortex_agent::{Effort, PermissionMode};

#[derive(Default)]
pub(super) struct Choices {
    /// `None` while the user's own settings decide it, and for
    /// `BypassPermissions`, which is never asked for on the user's behalf.
    mode: Option<PermissionMode>,
    /// What the user was in when they picked Plan, to go on in once the
    /// plan is approved. The CLI only remembers it within one process.
    after_plan: Option<PermissionMode>,
    /// `after_plan` was picked as the plan was agreed to.
    agreed: bool,
    /// The user picked a mode here, so the settings no longer decide it.
    picked: bool,
    effort: Option<Effort>,
    /// The next effort reported is the new process's or model's own, not one
    /// the user typed.
    effort_reset: bool,
}

impl Choices {
    pub fn pick_mode(&mut self, mode: PermissionMode) {
        self.picked = true;
        self.agreed = false;
        let before = self.mode.replace(mode);
        self.after_plan = match (mode, before) {
            (PermissionMode::Plan, Some(PermissionMode::Plan)) => self.after_plan,
            (PermissionMode::Plan, before) => before,
            _ => None,
        };
        if mode == PermissionMode::BypassPermissions {
            self.mode = None;
        }
    }

    /// Has the plan the agent is in go on in `mode`, whoever began it.
    pub fn agree_to_plan(&mut self, mode: PermissionMode) {
        self.picked = true;
        self.mode = Some(PermissionMode::Plan);
        self.after_plan = Some(mode);
        self.agreed = true;
    }

    /// Has the user's own settings decide the mode again.
    pub fn unpick_mode(&mut self) {
        self.picked = false;
        self.mode = None;
        self.after_plan = None;
    }

    pub fn mode(&self) -> Option<PermissionMode> {
        self.mode
    }

    pub fn after_plan(&self) -> Option<PermissionMode> {
        self.after_plan
    }

    /// The mode picked that asks less than `AskBeforeEdits`: the one lost
    /// when the agent falls back to asking.
    pub fn held_mode(&self) -> Option<PermissionMode> {
        self.mode.filter(|mode| {
            matches!(
                mode,
                PermissionMode::Auto | PermissionMode::EditAutomatically
            )
        })
    }

    /// Takes the mode a process says it started in, and returns the one to
    /// ask it for instead. Auto and Edit automatically from the user's
    /// settings count as picked.
    pub fn on_started_in(&mut self, reported: PermissionMode) -> Option<PermissionMode> {
        self.effort_reset = true;
        if !self.picked && self.mode.is_none() {
            self.mode = Some(reported);
            self.mode = self.held_mode();
        }
        self.held_mode().filter(|held| *held != reported)
    }

    /// Takes a change from mode `before` to `reported`, and returns the
    /// mode to ask for again when the agent left the one picked. Plan is a
    /// mode the agent enters and leaves by itself.
    pub fn on_mode(
        &mut self,
        before: PermissionMode,
        reported: PermissionMode,
    ) -> Option<PermissionMode> {
        let left_plan = before == PermissionMode::Plan && reported != PermissionMode::Plan;
        if left_plan && self.mode == Some(PermissionMode::Plan) {
            self.mode = self.after_plan.take();
            if std::mem::take(&mut self.agreed) {
                return self.mode.filter(|mode| *mode != reported);
            }
        }
        // Allowing all edits from a permission prompt is the user's choice.
        if self.mode == Some(PermissionMode::AskBeforeEdits)
            && reported == PermissionMode::EditAutomatically
        {
            self.mode = None;
        }
        let held = self.held_mode()?;
        let fell =
            (before == held || left_plan) && reported != held && reported != PermissionMode::Plan;
        fell.then_some(held)
    }

    pub fn pick_effort(&mut self, effort: Effort) {
        self.effort = Some(effort);
        self.effort_reset = false;
    }

    pub fn effort(&self) -> Option<Effort> {
        self.effort
    }

    /// Keeps `effort` as the choice unless there is one, before something
    /// that changes what the agent reports.
    pub fn hold_effort(&mut self, effort: Option<Effort>) {
        self.effort = self.effort.or(effort);
    }

    pub fn on_model(&mut self) {
        self.effort_reset = true;
    }

    /// Takes the effort in use on a model that takes `supported`, and
    /// returns the one to ask for again when a new process or model lost it. A model
    /// that does not take the pick runs on its own; the pick stays for the
    /// next one that does.
    pub fn on_effort(&mut self, reported: Option<Effort>, supported: &[Effort]) -> Option<Effort> {
        let reset = std::mem::take(&mut self.effort_reset);
        let picked = self.effort?;
        if reported == Some(picked) || !supported.contains(&picked) {
            return None;
        }
        if reset {
            return Some(picked);
        }
        // Typed as `/effort`.
        self.effort = reported.or(self.effort);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PermissionMode::{AskBeforeEdits, Auto, BypassPermissions, EditAutomatically, Plan};

    fn picked(modes: &[PermissionMode]) -> Choices {
        let mut choices = Choices::default();
        for mode in modes {
            choices.pick_mode(*mode);
        }
        choices
    }

    #[test]
    fn a_picked_mode_is_asked_for_again_once_when_the_agent_leaves_it() {
        for mode in [Auto, EditAutomatically] {
            let mut choices = picked(&[mode]);
            assert_eq!(choices.on_mode(mode, AskBeforeEdits), Some(mode));
            assert_eq!(choices.on_mode(AskBeforeEdits, AskBeforeEdits), None);
            assert_eq!(choices.on_mode(AskBeforeEdits, mode), None);
            assert_eq!(choices.on_started_in(AskBeforeEdits), Some(mode));
        }
    }

    #[test]
    fn auto_stays_after_all_edits_are_allowed() {
        let mut choices = picked(&[Auto]);
        assert_eq!(choices.on_mode(Auto, EditAutomatically), Some(Auto));
        let mut choices = picked(&[AskBeforeEdits]);
        assert_eq!(choices.on_mode(AskBeforeEdits, EditAutomatically), None);
        assert_eq!(choices.mode(), None, "what is reported counts from here");
    }

    #[test]
    fn a_plan_the_agent_makes_by_itself_leaves_the_pick() {
        let mut choices = picked(&[Auto]);
        assert_eq!(choices.on_mode(Auto, Plan), None);
        assert_eq!(choices.mode(), Some(Auto));
        assert_eq!(choices.on_mode(Plan, AskBeforeEdits), Some(Auto));
    }

    #[test]
    fn an_approved_plan_goes_on_in_the_mode_before_it() {
        let mut choices = picked(&[Auto, Plan, Plan]);
        assert_eq!(choices.on_mode(Auto, Plan), None);
        assert_eq!(choices.mode(), Some(Plan));
        assert_eq!(choices.on_started_in(Plan), None, "a restarted process");
        assert_eq!(choices.on_mode(Plan, AskBeforeEdits), Some(Auto));
        assert_eq!(choices.mode(), Some(Auto));
    }

    #[test]
    fn a_plan_goes_on_in_the_mode_it_was_agreed_to_in() {
        for (before, agreed) in [
            (vec![Auto], AskBeforeEdits),
            (vec![AskBeforeEdits, Plan], EditAutomatically),
            (vec![], EditAutomatically),
        ] {
            let mut choices = picked(&before);
            choices.agree_to_plan(agreed);
            assert_eq!(choices.on_mode(Plan, Auto), Some(agreed), "{before:?}");
            assert_eq!(choices.on_mode(Auto, agreed), None);
            assert_eq!(choices.mode(), Some(agreed));

            let mut choices = picked(&before);
            choices.agree_to_plan(agreed);
            assert_eq!(choices.on_mode(Plan, agreed), None, "it is there already");
        }
    }

    #[test]
    fn no_mode_is_asked_for_that_asks_less_than_the_last_pick() {
        let mut choices = picked(&[Auto, AskBeforeEdits]);
        assert_eq!(choices.on_started_in(Auto), None);
        assert_eq!(choices.on_mode(Auto, AskBeforeEdits), None);

        let mut choices = picked(&[Auto, AskBeforeEdits, Plan]);
        assert_eq!(choices.on_mode(Plan, AskBeforeEdits), None);
        assert_eq!(choices.held_mode(), None);

        let mut choices = picked(&[Auto, Plan, AskBeforeEdits]);
        assert_eq!(choices.on_mode(Plan, AskBeforeEdits), None);
        assert_eq!(choices.held_mode(), None);

        let mut choices = picked(&[Auto, BypassPermissions]);
        assert_eq!(choices.on_mode(Auto, BypassPermissions), None);
        assert_eq!(choices.on_mode(BypassPermissions, AskBeforeEdits), None);
        assert_eq!(choices.on_started_in(AskBeforeEdits), None);
    }

    #[test]
    fn auto_from_the_users_settings_counts_as_picked() {
        let mut choices = Choices::default();
        assert_eq!(choices.on_started_in(Auto), None);
        assert_eq!(choices.on_mode(Auto, AskBeforeEdits), Some(Auto));

        for mode in [AskBeforeEdits, Plan, BypassPermissions] {
            let mut choices = Choices::default();
            assert_eq!(choices.on_started_in(mode), None);
            assert_eq!(choices.mode(), None);
        }
    }

    #[test]
    fn the_effort_survives_models_that_do_not_take_it() {
        let mut choices = Choices::default();
        choices.pick_effort(Effort::Max);
        choices.on_model();
        assert_eq!(choices.on_effort(Some(Effort::High), &[Effort::High]), None);
        assert_eq!(choices.effort(), Some(Effort::Max));
        choices.on_model();
        let all = [Effort::High, Effort::Max];
        assert_eq!(
            choices.on_effort(Some(Effort::High), &all),
            Some(Effort::Max)
        );
        assert_eq!(choices.on_effort(Some(Effort::Max), &all), None);
    }

    #[test]
    fn a_new_process_does_not_change_the_effort() {
        let mut choices = Choices::default();
        choices.pick_effort(Effort::High);
        choices.on_started_in(AskBeforeEdits);
        let all = [Effort::Low, Effort::High];
        assert_eq!(
            choices.on_effort(Some(Effort::Low), &all),
            Some(Effort::High)
        );
        assert_eq!(choices.effort(), Some(Effort::High));
    }

    #[test]
    fn a_typed_effort_becomes_the_choice() {
        let mut choices = Choices::default();
        choices.pick_effort(Effort::High);
        let all = [Effort::Low, Effort::High];
        assert_eq!(choices.on_effort(Some(Effort::Low), &all), None);
        assert_eq!(choices.effort(), Some(Effort::Low));
    }
}
