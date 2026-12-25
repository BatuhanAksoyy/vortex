//! What a subagent told of itself, and what follows from it.

use std::time::{Duration, SystemTime};

use vortex_agent::SubagentChange;

use super::{Step, StopAttempt, Subagent};

/// One that just began needs no clock yet.
const WORTH_TELLING: Duration = Duration::from_secs(5);

impl Subagent {
    /// What it did, without the words its report says again.
    pub fn steps_before_report(&self) -> &[Step] {
        let report = self.summary.as_deref().map(str::trim);
        match self.steps.split_last() {
            Some((Step::Text(last), before)) if Some(last.trim()) == report => before,
            _ => &self.steps,
        }
    }

    /// How long it has worked, or did: it counts itself, but tells only now
    /// and then.
    pub fn took(&self, now: SystemTime) -> Option<Duration> {
        let told = self.usage.map(|usage| usage.duration);
        let runs = self.began.filter(|_| self.end.is_none());
        let runs = runs.and_then(|began| now.duration_since(began).ok());
        told.max(runs.filter(|runs| *runs >= WORTH_TELLING))
    }

    pub(super) fn apply(&mut self, change: SubagentChange) -> bool {
        match change {
            SubagentChange::Model(model) if self.model.is_none() => self.model = Some(model),
            SubagentChange::Request(tokens) => self.request = Some(tokens),
            SubagentChange::Text(text) => self.steps.push(Step::Text(text)),
            SubagentChange::Resumed { message } => {
                self.steps.push(Step::Message(message));
                self.end = None;
                self.stop = None;
                self.summary = None;
                self.activity = None;
            }
            SubagentChange::Progress { activity, usage } if self.end.is_none() => {
                self.activity = Some(activity).filter(|activity| !activity.is_empty());
                self.usage = Some(usage);
            }
            change => return self.settle(change),
        }
        true
    }

    fn settle(&mut self, change: SubagentChange) -> bool {
        match change {
            SubagentChange::StopFailed if self.end.is_none() => {
                self.stop = Some(StopAttempt::Failed);
            }
            SubagentChange::Finished {
                end,
                summary,
                usage,
            } => {
                self.end = Some(end);
                self.stop = None;
                self.summary = Some(summary).filter(|summary| !summary.is_empty());
                self.usage = usage.or(self.usage);
            }
            _ => return false,
        }
        true
    }
}
