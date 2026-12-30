//! The rows of the accounts panel: each harness's usual sign-in first, then
//! the accounts added for it, each with the usage it last reported.

use gpui_kit::App;
use vortex_accounts::{UsualSignIn, usual_id};

use super::row_usage;
use crate::{
    backends::title,
    chat_view::{ChatView, accounts::short_plan},
};

/// One account as the panel lists it.
pub(super) struct Row {
    pub(super) id: String,
    /// `None` for a harness's usual sign-in.
    pub(super) account: Option<String>,
    pub(super) agent: &'static str,
    pub(super) name: String,
    pub(super) detail: String,
    /// The plan usage it last reported.
    pub(super) usage: Option<row_usage::RowUsage>,
}

/// One harness's accounts.
pub(super) struct Group {
    pub(super) agent: &'static str,
    pub(super) rows: Vec<Row>,
    pub(super) can_add: bool,
    /// For another harness than the chat's own that keeps its accounts
    /// itself: the terminal command that signs in to it, so its sign-in is
    /// there to be found from any chat.
    pub(super) sign_in_command: Option<String>,
}

/// Every harness the chat offers, with its rows.
pub(super) fn groups(view: &ChatView, cx: &App) -> Vec<Group> {
    let accounts = view.accounts.read(cx);
    let known = |id: &str| {
        accounts.usage(id).map(|known| row_usage::RowUsage {
            usage: known.usage,
            reported_at: Some(known.reported_at),
        })
    };
    // The chat's own account reports live, ahead of what was kept.
    let usage_of = |agent: &str, account: Option<&str>, id: &str| {
        // The usual sign-in asked in a process of its own is not told by the
        // session, which may report an added account's numbers.
        let in_use = agent == view.backend.name()
            && view.account.as_deref() == account
            && !accounts.usual_is_asked_apart(id);
        if in_use {
            Some(row_usage::RowUsage {
                usage: view.agent.usage(),
                reported_at: view.agent.usage_updated_at(),
            })
        } else {
            known(id)
        }
    };
    view.offered_agents(cx)
        .into_iter()
        .map(|agent| {
            let usual = accounts.usual(agent);
            let usual_row = Row {
                id: usual_id(agent),
                account: None,
                agent,
                // An API key has no email address.
                name: usual
                    .map(|usual| usual.email.clone())
                    .filter(|email| !email.is_empty())
                    .unwrap_or_else(|| format!("Default {} sign-in", title(agent))),
                detail: usual_detail(usual),
                usage: usage_of(agent, None, &usual_id(agent)),
            };
            let added = accounts.added_for(agent).map(|account| Row {
                id: account.id.clone(),
                account: Some(account.id.clone()),
                agent,
                name: account.email.clone(),
                detail: short_plan(&account.plan).to_owned(),
                usage: usage_of(agent, Some(&account.id), &account.id),
            });
            let backend = view
                .backends
                .as_ref()
                .map_or_else(|| view.backend.clone(), |backends| backends.get(agent));
            Group {
                agent,
                can_add: backend.supports_accounts(),
                sign_in_command: (agent != view.backend.name() && !backend.supports_accounts())
                    .then(|| backend.sign_in_command())
                    .flatten(),
                rows: std::iter::once(usual_row).chain(added).collect(),
            }
        })
        .collect()
}

/// What a usual sign-in's row says beside its name: that it is the usual
/// one, and its plan once known.
fn usual_detail(usual: Option<&UsualSignIn>) -> String {
    match usual.map(|usual| short_plan(&usual.plan)) {
        Some(plan) if !plan.is_empty() => format!("Default sign-in, {plan}"),
        _ => "Default sign-in".to_owned(),
    }
}
