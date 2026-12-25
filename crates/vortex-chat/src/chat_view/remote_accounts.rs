//! Every account of every harness as a paired phone's accounts page shows
//! them: the usual sign-in first, each with the usage it last reported and
//! whether a limit stops it. Usage is the one kept for all chats, so a
//! chat's view of its own account is the same as the other chats'.

use std::time::SystemTime;

use gpui_kit::App;
use vortex_agent::Limited;

use super::{
    ChatView,
    accounts::short_plan,
    remote_meters::{RemoteMeter, limit_meters},
};
use crate::clock;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteAccount {
    /// Empty for the harness's usual sign-in.
    pub id: String,
    pub name: String,
    pub detail: String,
    pub usual: bool,
    pub meters: Vec<RemoteMeter>,
    pub limit: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteHarnessAccounts {
    pub id: String,
    pub name: String,
    pub accounts: Vec<RemoteAccount>,
}

/// What a limit says, as the desktop's notice does; empty when none is
/// reached at `now`.
pub(super) fn limit_words(limited: Option<Limited>, now: SystemTime) -> String {
    let Some(limited) = limited.filter(|limited| limited.until.is_none_or(|until| until > now))
    else {
        return String::new();
    };
    match limited.until {
        Some(until) => format!(
            "Usage limit reached, resets {}",
            clock::reset_label(until, now)
        ),
        None => "Usage limit reached".to_owned(),
    }
}

impl ChatView {
    /// What stops this chat's messages now, in words; empty when nothing does.
    #[must_use]
    pub fn remote_limit(&self) -> String {
        let now = SystemTime::now();
        limit_words(self.agent.limit_at(now), now)
    }

    /// The accounts of every harness Vortex offers, with their usage.
    #[must_use]
    pub fn remote_accounts(&self, cx: &App) -> Vec<RemoteHarnessAccounts> {
        let now = SystemTime::now();
        let accounts = self.accounts.read(cx);
        let account = |id: &str, name: String, detail: String, usual: bool| {
            let known = accounts.usage(id).map(|known| known.usage);
            RemoteAccount {
                id: if usual { String::new() } else { id.to_owned() },
                name,
                detail,
                usual,
                meters: known.map_or_default(|usage| limit_meters(&usage, None, now)),
                limit: limit_words(known.and_then(|usage| usage.limited), now),
            }
        };
        self.offered_agents(cx)
            .into_iter()
            .map(|agent| {
                let usual = accounts.usual(agent);
                let usual_row = account(
                    &vortex_accounts::usual_id(agent),
                    usual.map_or_else(
                        || format!("Default {} sign-in", crate::agent_title(agent)),
                        |usual| usual.email.clone(),
                    ),
                    usual.map_or_else(String::new, |usual| short_plan(&usual.plan).to_owned()),
                    true,
                );
                let added = accounts.added_for(agent).map(|added| {
                    account(
                        &added.id,
                        added.email.clone(),
                        short_plan(&added.plan).to_owned(),
                        false,
                    )
                });
                RemoteHarnessAccounts {
                    id: agent.to_owned(),
                    name: crate::agent_title(agent).to_owned(),
                    accounts: std::iter::once(usual_row).chain(added).collect(),
                }
            })
            .collect()
    }
}
