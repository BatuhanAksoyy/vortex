//! The answers a permission card offers, by the kind of request it asks
//! about.

use vortex_agent::{Decision, PermissionMode, Remember, RuleScope};

use super::{CardEvent, PermissionPrompt};

/// An answer's id, its words, and what picking it does.
pub(super) type PromptOption = (&'static str, &'static str, CardEvent);

impl PermissionPrompt {
    pub(super) fn options(&self) -> Vec<PromptOption> {
        if self.request.is_plan() {
            return self.plan_options().to_vec();
        }
        let always = |scope| {
            CardEvent::Answered(if self.exact {
                Decision::AllowExactly(scope)
            } else {
                Decision::AllowAlways(scope)
            })
        };
        let yes = CardEvent::Answered(Decision::Allow);
        let mut options = vec![("permission-yes", "Yes", yes)];
        match self.request.remember {
            Some(Remember::Rules(_)) => options.extend([
                (
                    "permission-session",
                    "Yes, for this session",
                    always(RuleScope::Session),
                ),
                (
                    "permission-always",
                    "Yes, and don't ask again in this project",
                    always(RuleScope::Project),
                ),
                (
                    "permission-everywhere",
                    "Yes, and don't ask again in any project",
                    always(RuleScope::User),
                ),
            ]),
            Some(Remember::RulesEverywhere(_)) => options.push((
                "permission-everywhere",
                "Yes, and don't ask again in any project",
                always(RuleScope::User),
            )),
            Some(Remember::Session) => options.push((
                "permission-session",
                "Yes, for this session",
                always(RuleScope::Session),
            )),
            Some(Remember::ProjectRule) => options.push((
                "permission-always",
                "Yes, and don't ask again in this project",
                always(RuleScope::Project),
            )),
            Some(Remember::AcceptEdits) => options.push((
                "permission-always",
                "Yes, and accept all edits in this session",
                always(RuleScope::Session),
            )),
            None => {}
        }
        options.push(("permission-no", "No", refused(None)));
        options
    }

    /// As Claude Code's own terminal asks about a plan.
    fn plan_options(&self) -> [PromptOption; 3] {
        let unasked = match self.unasked {
            PermissionMode::Auto => "Yes, and go on in auto mode",
            _ => "Yes, and don't ask about edits",
        };
        let each = CardEvent::Planned(PermissionMode::AskBeforeEdits);
        [
            (
                "permission-plan-unasked",
                unasked,
                CardEvent::Planned(self.unasked),
            ),
            ("permission-yes", "Yes, and ask before each edit", each),
            ("permission-no", "No, keep planning", refused(None)),
        ]
    }
}

pub(super) fn refused(feedback: Option<String>) -> CardEvent {
    CardEvent::Answered(Decision::Deny { feedback })
}
