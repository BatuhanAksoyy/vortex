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
    /// What the mode is called, also when it is not among `modes`: some are
    /// only set on the computer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mode_name: String,
    /// Whether the agent asks for nothing in the mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unasked: bool,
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
    /// Set while a usage limit stops the session's messages, saying so and
    /// when it resets, as the desktop's notice does. Empty when none does.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub limit: String,
    /// When that limit opens, in milliseconds since the epoch: a message may
    /// be sent to wait for it. None from a Vortex that takes no such one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_opens_at: Option<u64>,
    /// Whether the limit cut a turn off, which an empty message sent to wait
    /// goes on with.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut_off: bool,
    /// The messages waiting for the running turn to end, the next one first,
    /// each named by its text; the phone may have one dropped by its id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<Choice>,
}

/// A `/` command the session's agent offers, for the phone's command menu:
/// its name without the slash, what it does, what may follow it and its
/// other names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

/// A figure the desktop shows for a session, worded as it shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meter {
    pub name: String,
    /// What it is called, for a page that knows more than the names the
    /// first ones went by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub value: String,
    /// How full it is, 0–100, for a meter that fills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// When a limit starts over, in milliseconds since the epoch, for the
    /// phone to count down to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<u64>,
}

/// A harness a new session may run on, and the accounts added for it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Harness {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub accounts: Vec<Choice>,
}

/// One account of a harness with the usage it last reported, for the
/// phone's accounts page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountUsage {
    /// What `Controls::account` and `SetAccount` call it; empty for the
    /// harness's usual sign-in.
    pub id: String,
    pub name: String,
    /// Its plan.
    #[serde(default)]
    pub detail: String,
    /// The harness's own sign-in, which no account was added for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub usual: bool,
    /// Its usage windows, worded as the session's meters are; none until it
    /// has reported any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meters: Vec<Meter>,
    /// Set while a usage limit stops it, and when it resets.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub limit: String,
}

/// A harness with every account it signs in with, the usual sign-in first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessAccounts {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub accounts: Vec<AccountUsage>,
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
