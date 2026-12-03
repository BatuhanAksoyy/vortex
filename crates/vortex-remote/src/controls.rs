//! What the phone may change of a session, and the questions it may answer.
//! Everything here is a list the desktop offers; the phone's own choice is
//! checked against the desktop's lists again when it arrives, never trusted.

use serde::{Deserialize, Serialize};

/// One thing to choose, named for a person and by id for Vortex.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
}

/// A model, and the efforts it takes (their ids), lowest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChoice {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub efforts: Vec<Choice>,
}

/// What one session is set to, and what it may be set to. A control the
/// desktop does not offer for the session (a model list the agent has not
/// sent yet) is left empty, and the phone shows no control for it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Controls {
    pub session: String,
    /// The harness, such as `claude`, which a new session is started on.
    #[serde(default)]
    pub harness: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub models: Vec<ModelChoice>,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub modes: Vec<Choice>,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub accounts: Vec<Choice>,
    /// Whether a turn is running, which Stop and an account switch depend on.
    #[serde(default)]
    pub running: bool,
    /// What the desktop's working row says while the turn runs (a verb such
    /// as "Crafting", or "Compacting the conversation"), without its
    /// ellipsis. Empty when nothing runs, or from a Vortex that does not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub working: String,
    /// When the running turn began, in milliseconds since the Unix epoch, so
    /// the phone can count its time without a frame a second. 0 when nothing
    /// runs or from a Vortex that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<u64>,
    /// What new sessions may be started on: harness and its accounts.
    #[serde(default)]
    pub harnesses: Vec<Harness>,
}

/// A figure the desktop shows for a session, worded as it shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meter {
    pub name: String,
    pub value: String,
    /// How full it is, 0–100, for a meter that fills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// A harness a new session may run on, and the accounts added for it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Harness {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub accounts: Vec<Choice>,
}

/// A question the agent asks, with options to choose from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub header: String,
    pub text: String,
    #[serde(default)]
    pub multi_select: bool,
    /// The labels of the options; an answer is one of them, several joined
    /// with ", ", or the person's own words.
    #[serde(default)]
    pub options: Vec<Choice>,
}
