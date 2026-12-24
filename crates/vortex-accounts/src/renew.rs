//! Signing an added account in again, as its sign-in no longer holds.

use crate::Accounts;

impl Accounts {
    /// Account `id` signed in again in its own store, as `email` on `plan`.
    pub fn renew(&mut self, id: &str, email: String, plan: String) -> anyhow::Result<()> {
        *self.renewals.entry(id.to_owned()).or_default() += 1;
        // What was refused was the sign-in it had.
        self.not_before.remove(id);
        self.refused.remove(id);
        if let Some(account) = self.added.iter_mut().find(|account| account.id == id) {
            account.email = email;
            account.plan = plan;
        }
        self.save()
    }

    /// How often account `id` was signed in again: a process started before
    /// the last time may still hold the sign-in from then.
    #[must_use]
    pub fn renewals(&self, id: &str) -> u32 {
        self.renewals.get(id).copied().unwrap_or_default()
    }
}
