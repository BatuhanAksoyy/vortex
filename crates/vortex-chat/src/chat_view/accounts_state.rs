//! What the header's accounts panel keeps between redraws.

use gpui_kit::Task;
use vortex_agent::Provider;

/// A sign-in in progress; dropping it ends the CLI and with it the sign-in.
pub(super) struct PendingSignIn {
    /// The account reserved for it; none when the harness keeps its own.
    pub(super) id: Option<String>,
    _url: Task<()>,
    _done: Task<()>,
}

impl PendingSignIn {
    pub(super) fn new(id: Option<String>, url: Task<()>, done: Task<()>) -> Self {
        Self {
            id,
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
