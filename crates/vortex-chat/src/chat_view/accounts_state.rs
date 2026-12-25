//! What the header's accounts panel keeps between redraws.

use std::collections::BTreeMap;

use gpui_kit::Task;
use serde::{Deserialize, Serialize};
use vortex_accounts::Accounts;
use vortex_agent::Provider;

/// The sign-in chosen for a chat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignIn {
    /// The harness's own, which it had before Vortex.
    Usual,
    /// An account added in Vortex, by id.
    Added(String),
}

impl SignIn {
    /// Whether it can still be used, as an added account may be removed.
    #[must_use]
    pub fn is_there(&self, accounts: &Accounts) -> bool {
        match self {
            Self::Usual => true,
            Self::Added(id) => accounts.find(id).is_some(),
        }
    }
}

/// What decides which account the chat runs with, beside the one it has.
#[derive(Default)]
pub(super) struct Choice {
    /// The usual sign-in was chosen, which an account added later does not
    /// change.
    pub(super) usual: bool,
    /// An account is being added from this chat, which moves to it.
    pub(super) takes_added: bool,
    /// The account the conversation was left with was removed since, which it
    /// is told once it shows.
    pub(super) was_removed: bool,
    /// The sign-in last used in the chat's project, by harness.
    pub(super) in_project: BTreeMap<String, SignIn>,
}

/// A sign-in in progress; dropping it ends the CLI and with it the sign-in.
pub(super) struct PendingSignIn {
    /// The account reserved for it; none when the harness keeps its own.
    pub(super) id: Option<String>,
    /// The page it goes on at, once known, for a browser that did not open.
    pub(super) page: Option<String>,
    _url: Task<()>,
    _done: Task<()>,
}

impl PendingSignIn {
    pub(super) fn new(id: Option<String>, url: Task<()>, done: Task<()>) -> Self {
        Self {
            id,
            page: None,
            _url: url,
            _done: done,
        }
    }
}

/// The header's accounts panel.
#[derive(Default)]
pub(super) struct AccountsPanel {
    pub(super) open: bool,
    pub(super) signing_in: Option<PendingSignIn>,
    pub(super) error: Option<String>,
    pub(super) notice: Option<String>,
    /// The turn that failed for want of a sign-in goes again once there is
    /// one.
    pub(super) then_try_again: bool,
    /// The sign-ins a harness with accounts of its own offers, read when the
    /// panel opens.
    pub(super) providers: Vec<Provider>,
    pub(super) providers_task: Option<Task<()>>,
}
