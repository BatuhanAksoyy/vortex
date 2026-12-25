//! How much of the plan's limits and of the context window is spent.

use std::time::SystemTime;

/// How much of the subscription's usage limits is spent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Usage {
    /// The short window (five hours for Claude).
    pub session: Option<UsageWindow>,
    /// The long window, a week for Claude.
    pub weekly: Option<UsageWindow>,
    /// How many days the long window spans, when the agent says and it is
    /// no week: Codex's free plan has a single 30-day window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_window_days: Option<u16>,
    /// Set while a limit is reached and messages would be refused.
    pub limited: Option<Limited>,
    /// Everything the plan has: the answer to an ask. What an agent reports
    /// during a turn may tell of one window only.
    #[serde(skip)]
    pub whole: bool,
}

impl Usage {
    /// This report, with what it leaves out as `known` had it unless it is
    /// whole. The long window's length comes with the window.
    #[must_use]
    pub fn over(self, known: Self) -> Self {
        if self.whole {
            return Self {
                whole: false,
                ..self
            };
        }
        let long = if self.weekly.is_some() { self } else { known };
        Self {
            session: self.session.or(known.session),
            weekly: long.weekly,
            long_window_days: long.long_window_days,
            limited: self.limited,
            whole: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UsageWindow {
    /// Whole percent used, 0–100.
    pub percent: u8,
    pub resets_at: Option<SystemTime>,
}

impl UsageWindow {
    /// Whether it started over since it was reported, so that its percent
    /// no longer holds.
    #[must_use]
    pub fn is_over(&self, now: SystemTime) -> bool {
        self.resets_at.is_some_and(|at| at <= now)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Limited {
    /// When sending works again, if the agent says.
    pub until: Option<SystemTime>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextUsage {
    pub used_tokens: u64,
    pub max_tokens: u64,
    /// Whole percent in use as the agent itself shows it, when it says.
    pub percent: Option<u64>,
    /// Where the context goes, as the agent breaks it down; empty when it
    /// does not.
    pub categories: Vec<ContextCategory>,
}

/// One part of the context, e.g. the system prompt or the messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextCategory {
    pub name: String,
    pub tokens: u64,
    pub kind: ContextKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextKind {
    /// Counted in [`ContextUsage::used_tokens`].
    Used,
    /// Loaded only when needed, so not counted as used.
    Deferred,
    /// Kept free so the conversation can be compacted.
    Buffer,
    Free,
}
