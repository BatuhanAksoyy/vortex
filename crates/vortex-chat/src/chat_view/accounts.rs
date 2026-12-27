//! Which account the chat runs with, and moving the conversation to another
//! one.

use std::collections::BTreeMap;

use gpui_kit::{App, Context, Subscription, Window};
use vortex_accounts::{Accounts, KnownUsage, UsualSignIn, usual_id};
use vortex_agent::AgentEvent;

use super::{ChatView, accounts_state::SignIn};
use crate::{
    alert,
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

    /// The sign-in the chat runs with.
    #[must_use]
    pub fn sign_in(&self) -> SignIn {
        self.account.clone().map_or(SignIn::Usual, SignIn::Added)
    }

    /// Runs the chat with `sign_in` from its first process, as when a kept
    /// layout reopens it. Ignored once a process has started, and for an
    /// account no longer added.
    pub fn start_signed_in(&mut self, sign_in: &SignIn, cx: &mut Context<Self>) {
        if self.session.is_some() {
            return;
        }
        if !sign_in.is_there(self.accounts.read(cx)) {
            self.choice.was_removed = true;
            return;
        }
        let id = match sign_in {
            SignIn::Usual => None,
            SignIn::Added(id) => Some(id.clone()),
        };
        self.choice.usual = id.is_none() && self.has_added_accounts(cx);
        if id == self.account {
            return;
        }
        let left = std::mem::replace(&mut self.account, id.clone());
        self.agent.change_account(left, id.as_deref());
        self.recall_usage(cx);
        cx.notify();
    }

    /// The sign-ins last used in the chat's project, by harness: a harness
    /// picked while the chat is blank starts on its own.
    pub fn know_project_sign_ins(&mut self, last: BTreeMap<String, SignIn>) {
        self.choice.in_project = last;
    }

    /// The sign-in last used in the chat's project on harness `agent`,
    /// while it is still there; else the first account added.
    pub(super) fn first_sign_in(&self, agent: &str, cx: &App) -> Option<String> {
        let accounts = self.accounts.read(cx);
        let last = self.choice.in_project.get(agent);
        match last.filter(|last| last.is_there(accounts)) {
            Some(SignIn::Usual) => None,
            Some(SignIn::Added(id)) => Some(id.clone()),
            None => first_added(accounts, agent),
        }
    }

    /// The name of the plan the chat runs on, once known: "Max".
    pub(super) fn plan(&self, cx: &App) -> Option<String> {
        let accounts = self.accounts.read(cx);
        let plan = match &self.account {
            Some(id) => &accounts.find(id)?.plan,
            None => &self.agent.account()?.plan,
        };
        let plan = short_plan(plan);
        (!plan.is_empty()).then(|| plan.to_owned())
    }

    pub(super) fn set_accounts_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open && !self.accounts_panel.open {
            self.accounts_panel.error = None;
            self.accounts_panel.notice = None;
            self.ask_others_usage(cx);
            self.read_providers(cx);
        } else if !open && self.accounts_panel.signing_in.is_none() {
            self.accounts_panel.then_try_again = false;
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
        let notice = self.removed_notice(next.as_deref(), cx);
        self.move_to_account(next.as_deref(), notice, window, cx);
    }

    /// Says that the conversation goes on with `next`, as its own account
    /// was removed.
    fn removed_notice(&self, next: Option<&str>, cx: &App) -> String {
        let next = next.map_or_else(
            || "your default sign-in".to_owned(),
            |next| self.account_label(next, cx),
        );
        format!("Its account was removed; continuing with {next}")
    }

    /// Tells a reopened conversation of an account removed while it was
    /// closed.
    pub(super) fn tell_removed_account(&mut self, cx: &App) {
        if std::mem::take(&mut self.choice.was_removed) {
            let notice = self.removed_notice(self.account.as_deref(), cx);
            let _ = self.transcript.push_notice(notice);
        }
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
        self.choice.usual = id.is_none() && self.has_added_accounts(cx);
        self.choice.takes_added = false;
        let left = std::mem::replace(&mut self.account, id.map(str::to_owned));
        self.agent.change_account(left, id);
        self.recall_usage(cx);
        self.session = None;
        self.sync_limit_timer(cx);
        let change = self.transcript.push_notice(notice);
        self.apply_change(change, cx);
        self.warm_session(window, cx);
        if std::mem::take(&mut self.limit.cut) {
            self.submit(super::handoff::CARRY_ON.into(), window, cx);
        }
        self.after_limit(cx);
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

    /// Leaves the usual sign-in for the first account added, between turns:
    /// in the chat it is added from, and in those with nothing said yet. A
    /// conversation stays with the sign-in it was held on.
    pub(super) fn adopt_added_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.account.is_some() {
            return;
        }
        let Some(first) = first_added(self.accounts.read(cx), self.backend.name()) else {
            self.choice.usual = false;
            return;
        };
        if !self.choice.usual && (self.choice.takes_added || self.is_blank()) {
            let agent = self.backend.name();
            self.pick_account(agent, Some(first), window, cx);
        }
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
        let remove = move |_: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |view, cx| view.remove_account(&id, cx));
        };
        alert::confirm(
            format!("Remove {label}?"),
            format!(
                "Its sign-in is deleted from {}. Sessions using it carry on with another account, or \
                 your default sign-in. You can add the account again by signing in.",
                // Claude Code keeps a sign-in there on macOS alone.
                if cfg!(target_os = "macos") {
                    "Vortex and the Keychain"
                } else {
                    "Vortex"
                }
            ),
            ("Remove account", remove),
            window,
            cx,
        );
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

/// "Claude Max" is "Max".
pub(super) fn short_plan(plan: &str) -> &str {
    plan.strip_prefix("Claude ").unwrap_or(plan)
}
