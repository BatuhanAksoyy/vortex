//! The account the CLI says it is signed in with.

use serde::Deserialize;
use serde_json::Value;
use vortex_agent::Account;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireAccount {
    #[serde(default)]
    email: String,
    #[serde(default)]
    organization: String,
    #[serde(default)]
    subscription_type: String,
    /// `none` without a sign-in, unless the CLI goes to another provider or
    /// uses an API key.
    #[serde(default)]
    token_source: String,
    api_key_source: Option<String>,
}

impl WireAccount {
    pub fn is_signed_out(&self) -> bool {
        self.token_source == "none" && self.api_key_source.is_none()
    }

    pub fn known(self) -> Option<Account> {
        (!self.is_signed_out()).then_some(Account {
            email: self.email,
            organization: self.organization,
            plan: self.subscription_type,
        })
    }
}

/// The account a finished sign-in reports, if it names one.
pub fn signed_in(response: &Value) -> Option<Account> {
    let account: WireAccount = crate::control::decode(response.get("account")?.clone())?;
    account.known().filter(|account| !account.email.is_empty())
}
