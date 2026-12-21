//! Which account the chat runs with: moving the conversation to another
//! account, and adding one by signing in through the browser.

use gpui_kit::{
    AppContext as _, Context, Subscription, Window,
    component::{WindowExt as _, button::ButtonVariant},
};
use vortex_accounts::{Account, Accounts, KnownUsage, UsualSignIn, usual_id};
use vortex_agent::AgentEvent;

use super::{ChatView, accounts_state::PendingSignIn};
use crate::{
    transcript::Status,
    usage_share::{self, AccountKey},
};

impl ChatView {
    /// Whose session window the chat's requests count in.
    pub(super) fn share_key(&self) -> AccountKey {
        (self.backend.name(), self.account.clone())
    }

    /// Tells the account's ledger of this chat's requests and reports.
    pub(super) fn count_share(&self, event: &AgentEvent, cx: &mut Context<Self>) {
        let (key, chat) = (self.share_key(), cx.entity_id());
        let ledger = usage_share::ledger(cx);
        match event {
            AgentEvent::PromptTokens(_) => ledger.request_started(key, chat),
            AgentEvent::TurnEnded(_) => ledger.turn_ended(&key, chat),
            AgentEvent::Usage(usage) => ledger.reported(key, usage.session),
            _ => {}
        }
    }

    /// Takes the chat out of its accounts' ledgers once it closes.
    pub(super) fn forget_share_when_closed(cx: &mut Context<Self>) -> Subscription {
        let chat = cx.entity_id();
        cx.on_release(move |_, cx| usage_share::ledger(cx).forget(chat))
    }

    /// The id the chat's usage is kept under: its added account's, or its
    /// harness's usual sign-in's.
    pub(super) fn usage_id(&self) -> String {
        self.account
            .clone()
            .unwrap_or_else(|| usual_id(self.backend.name()))
    }

    /// Keeps the usage the chat's account just reported, for the other chats
    /// and the next start; with the usual sign-in, also who it is.
    pub(super) fn remember_usage(&self, cx: &mut Context<Self>) {
        let (id, agent) = (self.usage_id(), self.backend.name());
        let known = (self.agent.usage_updated_at()).map(|reported_at| KnownUsage {
            usage: self.agent.usage(),
            reported_at,
        });
        let usual = self
            .account
            .is_none()
            .then(|| self.agent.account())
            .flatten();
        let usual = usual.map(|account| UsualSignIn {
            email: account.email.clone(),
            plan: account.plan.clone(),
        });
        let kept = self.accounts.update(cx, |accounts, cx| {
            // The CLI names whichever account signed in last, which is an
            // added one once the chat runs on the usual sign-in with
            // accounts added: its numbers are not the usual sign-in's.
            let added = usual
                .as_ref()
                .is_some_and(|who| accounts.find_email(agent, &who.email).is_some());
            if added {
                return Ok(());
            }
            let usage = known.map_or(Ok(()), |known| accounts.set_usage(&id, known));
            let who = usual.map_or(Ok(()), |who| accounts.set_usual(agent, who));
            cx.notify();
            usage.and(who)
        });
        if let Err(error) = kept {
            log::warn!("cannot keep the account's usage: {error:#}");
        }
    }

    /// Shows the usage this chat's account last reported, in any chat.
    pub(crate) fn recall_usage(&mut self, cx: &Context<Self>) {
        let known = self.accounts.read(cx).usage(&self.usage_id());
        if let Some(known) = known {
            self.agent
                .recall_usage(known.usage, Some(known.reported_at));
        }
    }

    /// The added account the chat runs with, by id; `None` is the usual
    /// sign-in.
    #[must_use]
    pub fn account(&self) -> Option<&str> {
        self.account.as_deref()
    }

    /// Runs the chat with added account `id` from its first process, as
    /// when a kept layout reopens it. Ignored once a process has started,
    /// and for an account no longer added.
    pub fn start_with_account(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.session.is_some() || self.accounts.read(cx).find(id).is_none() {
            return;
        }
        let left = self.account.replace(id.to_owned());
        self.agent.change_account(left, Some(id));
        self.recall_usage(cx);
        cx.notify();
    }

    pub(super) fn set_accounts_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open && !self.accounts_panel.open {
            self.accounts_panel.error = None;
            self.accounts_panel.notice = None;
            self.ask_others_usage(cx);
            self.read_providers(cx);
        }
        self.accounts_panel.open = open;
        cx.notify();
    }

    /// Continues the conversation with account `id`: the process restarts
    /// with that account's sign-in and resumes the session, and a turn the
    /// usage limit cut off is taken up again. Not while a turn runs, which
    /// the restart would cut off.
    pub(super) fn switch_account(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let notice = format!("Switched to {}", self.account_label(id, cx));
        self.move_to_account(Some(id), notice, window, cx);
    }

    /// Switches the chat back to the CLI's default sign-in.
    pub(super) fn switch_to_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to_account(
            None,
            "Switched to the default sign-in".to_owned(),
            window,
            cx,
        );
    }

    /// Leaves an account another chat removed, between turns: for the first
    /// account still added, else the usual sign-in, which is what runs
    /// while none is added.
    pub(super) fn leave_removed_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.account.as_deref() else {
            return;
        };
        let accounts = self.accounts.read(cx);
        if accounts.find(id).is_some() {
            return;
        }
        let next = first_added(accounts, self.backend.name());
        let notice = match &next {
            Some(next) => format!(
                "Its account was removed; continuing with {}",
                self.account_label(next, cx)
            ),
            None => "Its account was removed; continuing with your default sign-in".to_owned(),
        };
        self.move_to_account(next.as_deref(), notice, window, cx);
    }

    fn move_to_account(
        &mut self,
        id: Option<&str>,
        notice: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.account.as_deref() == id || self.status() == Status::Running {
            return;
        }
        self.prefer_usual = id.is_none() && self.has_added_accounts(cx);
        let left = std::mem::replace(&mut self.account, id.map(str::to_owned));
        self.agent.change_account(left, id);
        self.recall_usage(cx);
        self.session = None;
        self.sync_limit_timer(cx);
        let change = self.transcript.push_notice(notice);
        self.apply_change(change, cx);
        self.ensure_session(window, cx);
        if std::mem::take(&mut self.cut_by_limit) {
            self.submit(super::handoff::CARRY_ON.into(), window, cx);
        }
        cx.emit(super::ChatEvent::AccountChanged);
        cx.notify();
    }

    pub(super) fn has_added_accounts(&self, cx: &Context<Self>) -> bool {
        self.accounts
            .read(cx)
            .added_for(self.backend.name())
            .next()
            .is_some()
    }

    /// Leaves the usual sign-in for the first added account once there is
    /// one, between turns.
    pub(super) fn adopt_added_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.account.is_some() {
            return;
        }
        let first = first_added(self.accounts.read(cx), self.backend.name());
        if first.is_none() {
            self.prefer_usual = false;
        }
        if let Some(id) = first
            && !self.prefer_usual
        {
            let agent = self.backend.name();
            self.pick_account(agent, Some(id), window, cx);
        }
    }

    /// Signs a new account of harness `agent` in; the CLI's sign-in page
    /// opens in the browser.
    pub(super) fn add_account(&mut self, agent: &str, cx: &mut Context<Self>) {
        if self.accounts_panel.signing_in.is_some() {
            return;
        }
        self.accounts_panel.error = None;
        self.accounts_panel.notice = None;
        match self.start_sign_in(agent, cx) {
            Ok(pending) => self.accounts_panel.signing_in = Some(pending),
            Err(error) => {
                self.accounts_panel.error = Some(format!("Cannot add an account: {error:#}"));
            }
        }
        cx.notify();
    }

    fn start_sign_in(&self, agent: &str, cx: &mut Context<Self>) -> anyhow::Result<PendingSignIn> {
        let backend = match &self.backends {
            Some(backends) => backends.get(agent),
            None => self.backend.clone(),
        };
        let agent = backend.name();
        let (id, env) = self.accounts.read(cx).reserve(agent)?;
        let sign_in = match backend.sign_in(env) {
            Ok(sign_in) => sign_in,
            Err(error) => {
                self.accounts.read(cx).release(&id);
                return Err(error);
            }
        };
        let url = sign_in.url;
        let opener = cx.spawn(async move |_, cx| {
            if let Ok(url) = url.recv().await {
                cx.update(|cx| cx.open_url(&url));
            }
        });
        let signing_in = cx.background_spawn(sign_in.done);
        let finished = id.clone();
        let done = cx.spawn(async move |this, cx| {
            let result = signing_in.await;
            let _ = this.update(cx, |this, cx| {
                this.finish_sign_in(&finished, agent, result, cx);
            });
        });
        Ok(PendingSignIn::new(Some(id), opener, done))
    }

    fn finish_sign_in(
        &mut self,
        id: &str,
        agent: &str,
        result: anyhow::Result<vortex_agent::Account>,
        cx: &mut Context<Self>,
    ) {
        self.accounts_panel.signing_in = None;
        let added = result.and_then(|signed_in| {
            self.accounts.update(cx, |accounts, cx| {
                let kept = keep(accounts, id, agent, signed_in);
                cx.notify();
                kept
            })
        });
        match added {
            Ok(notice) => self.accounts_panel.notice = Some(notice),
            Err(error) => {
                self.accounts.read(cx).release(id);
                self.accounts_panel.error = Some(format!("The sign-in failed: {error:#}"));
            }
        }
        cx.notify();
    }

    /// Asks before removing account `id`: its sign-in is deleted and cannot
    /// be brought back, only signed in again.
    pub(super) fn confirm_remove_account(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Open, the panel would take the click on the dialog's button for one
        // outside it.
        self.set_accounts_open(false, cx);
        let (view, id) = (cx.entity().downgrade(), id.to_owned());
        let label = self.account_label(&id, cx);
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (view, id) = (view.clone(), id.clone());
            alert
                .title(format!("Remove {label}?"))
                .description(
                    "Its sign-in is deleted from Vortex and the Keychain. Chats using it \
                     carry on with another account, or your default sign-in. You can add \
                     the account again by signing in.",
                )
                .confirm()
                .ok_text("Remove Account")
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, _, cx| {
                    let _ = view.update(cx, |view, cx| view.remove_account(&id, cx));
                    true
                })
        });
    }

    /// Forgets added account `id` and its sign-in. Not the account this chat
    /// runs with, which would leave the running session without one.
    pub(super) fn remove_account(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.account.as_deref() == Some(id) {
            return;
        }
        let label = self.account_label(id, cx);
        let removed = self.accounts.update(cx, |accounts, cx| {
            let removed = accounts.remove(id);
            cx.notify();
            removed
        });
        // The panel shows what became of it, so it opens again, after the
        // opening that clears what an earlier action left.
        self.set_accounts_open(true, cx);
        match removed {
            Ok(_) => self.accounts_panel.notice = Some(format!("Removed {label}.")),
            Err(error) => {
                self.accounts_panel.error = Some(format!("Cannot remove {label}: {error:#}"));
            }
        }
        cx.notify();
    }

    pub(super) fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self
            .accounts_panel
            .signing_in
            .take()
            .and_then(|pending| pending.id)
        {
            self.accounts.read(cx).release(&id);
        }
        cx.notify();
    }

    /// The name the panel and the transcript give added account `id`.
    pub(super) fn account_label(&self, id: &str, cx: &gpui_kit::App) -> String {
        self.accounts
            .read(cx)
            .find(id)
            .map_or_else(|| id.to_owned(), |account| account.email.clone())
    }
}

/// The id of the first account added for harness `agent`.
pub(crate) fn first_added(accounts: &Accounts, agent: &str) -> Option<String> {
    accounts
        .added_for(agent)
        .next()
        .map(|account| account.id.clone())
}

/// Adds the account signed in under `id`, unless it is already added; what
/// to tell the user.
fn keep(
    accounts: &mut Accounts,
    id: &str,
    agent: &str,
    signed_in: vortex_agent::Account,
) -> anyhow::Result<String> {
    if accounts.find_email(agent, &signed_in.email).is_some() {
        accounts.release(id);
        return Ok(format!("{} is already added.", signed_in.email));
    }
    let notice = format!("Added {}.", signed_in.email);
    accounts.add(Account {
        id: id.to_owned(),
        email: signed_in.email,
        plan: signed_in.plan,
        agent: agent.to_owned(),
    })?;
    Ok(notice)
}
