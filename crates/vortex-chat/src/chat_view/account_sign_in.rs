//! Signing an account in through the browser: one new to Vortex, or an added
//! one again, whose sign-in no longer holds.

use gpui_kit::{AppContext as _, Context, Window};
use vortex_accounts::{Account, Accounts};

use super::{ChatView, accounts_state::PendingSignIn, provider_sign_in::open_page};

/// Where a sign-in is kept, and the harness it is for.
struct Reserved {
    id: String,
    agent: &'static str,
}

/// An account a sign-in ended with.
struct SignedIn {
    id: String,
    /// What to tell the user.
    notice: String,
}

impl ChatView {
    /// Signs a new account of harness `agent` in; the CLI's sign-in page
    /// opens in the browser.
    pub(super) fn add_account(&mut self, agent: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_sign_in(agent, None, window, cx);
    }

    /// Signs added account `id` in again, in the place its sign-in has.
    pub(super) fn sign_in_again(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let account = self.accounts.read(cx).find(id);
        if let Some(agent) = account.map(|account| account.agent.clone()) {
            self.begin_sign_in(&agent, Some(id), window, cx);
        }
    }

    fn begin_sign_in(
        &mut self,
        agent: &str,
        again: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.accounts_panel.signing_in.is_some() {
            return;
        }
        self.accounts_panel.error = None;
        self.accounts_panel.notice = None;
        match self.start_sign_in(agent, again, window, cx) {
            Ok(pending) => self.accounts_panel.signing_in = Some(pending),
            Err(error) => {
                self.accounts_panel.error = Some(format!("Cannot sign in: {error:#}"));
            }
        }
        cx.notify();
    }

    fn start_sign_in(
        &self,
        agent: &str,
        again: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<PendingSignIn> {
        let backend = match &self.backends {
            Some(backends) => backends.get(agent),
            None => self.backend.clone(),
        };
        let agent = backend.name();
        let accounts = self.accounts.read(cx);
        let (id, env) = match again {
            Some(id) => (id.to_owned(), accounts.env(id)),
            None => accounts.reserve(agent)?,
        };
        let sign_in = match backend.sign_in(env) {
            Ok(sign_in) => sign_in,
            Err(error) => {
                accounts.release(&id);
                return Err(error);
            }
        };
        let opener = open_page(sign_in.url, cx);
        let signing_in = cx.background_spawn(sign_in.done);
        let reserved = Reserved {
            id: id.clone(),
            agent,
        };
        let done = cx.spawn_in(window, async move |this, cx| {
            let result = signing_in.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_sign_in(&reserved, result, window, cx);
            });
        });
        Ok(PendingSignIn::new(Some(id), opener, done))
    }

    fn finish_sign_in(
        &mut self,
        reserved: &Reserved,
        result: anyhow::Result<vortex_agent::Account>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.accounts_panel.signing_in = None;
        let (id, agent) = (reserved.id.as_str(), reserved.agent);
        // Set before the accounts tell of it, which is what moves the chat.
        self.choice.takes_added = agent == self.backend.name();
        let kept = result.and_then(|signed_in| {
            self.accounts.update(cx, |accounts, cx| {
                cx.notify();
                kept(accounts, id, agent, signed_in)
            })
        });
        match kept {
            Ok(signed_in) => {
                self.accounts_panel.notice = Some(signed_in.notice);
                self.go_on_signed_in(agent, signed_in.id, window, cx);
            }
            Err(error) => {
                self.choice.takes_added = false;
                self.accounts.read(cx).release(id);
                self.accounts_panel.error = Some(format!("The sign-in failed: {error:#}"));
            }
        }
        cx.notify();
    }

    /// Takes up the turn that failed for want of a sign-in, when it was
    /// asked for there.
    fn go_on_signed_in(
        &mut self,
        agent: &str,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !std::mem::take(&mut self.accounts_panel.then_try_again) {
            return;
        }
        self.set_accounts_open(false, cx);
        self.pick_account(agent, Some(id), window, cx);
        self.follow_renewal(window, cx);
        self.try_again(window, cx);
    }

    /// Restarts the chat's process once its account was signed in again, in
    /// any chat: the running one holds the sign-in from before.
    pub(super) fn follow_renewal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = &self.account else {
            return;
        };
        let renewals = self.accounts.read(cx).renewals(id);
        let Some(session) = &mut self.session else {
            return;
        };
        if std::mem::replace(&mut session.renewals, renewals) != renewals {
            self.restart_when_idle("Signed in again", window, cx);
        }
    }

    pub(super) fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        self.accounts_panel.then_try_again = false;
        let pending = self.accounts_panel.signing_in.take();
        if let Some(id) = pending.and_then(|pending| pending.id) {
            self.accounts.read(cx).release(&id);
        }
        cx.notify();
    }
}

fn kept(
    accounts: &mut Accounts,
    id: &str,
    agent: &str,
    signed_in: vortex_agent::Account,
) -> anyhow::Result<SignedIn> {
    if accounts.find(id).is_some() {
        renewed(accounts, id, agent, signed_in)
    } else {
        added(accounts, id, agent, signed_in)
    }
}

/// Adds the account signed in under `id`, unless it is already added.
fn added(
    accounts: &mut Accounts,
    id: &str,
    agent: &str,
    signed_in: vortex_agent::Account,
) -> anyhow::Result<SignedIn> {
    if let Some(known) = accounts.find_email(agent, &signed_in.email) {
        let known = known.id.clone();
        accounts.release(id);
        return Ok(SignedIn {
            id: known,
            notice: format!(
                "{} is already added. Its menu signs it in again.",
                signed_in.email
            ),
        });
    }
    let notice = format!("Added {}.", signed_in.email);
    accounts.add(Account {
        id: id.to_owned(),
        email: signed_in.email,
        plan: signed_in.plan,
        agent: agent.to_owned(),
    })?;
    let id = id.to_owned();
    Ok(SignedIn { id, notice })
}

/// Keeps what added account `id` signed in as this time, which the user may
/// have made another account than before.
fn renewed(
    accounts: &mut Accounts,
    id: &str,
    agent: &str,
    signed_in: vortex_agent::Account,
) -> anyhow::Result<SignedIn> {
    let email = signed_in.email;
    let twin = accounts.find_email(agent, &email);
    if let Some(twin) = twin.map(|it| it.id.clone()).filter(|twin| twin != id) {
        accounts.remove(id)?;
        return Ok(SignedIn {
            id: twin,
            notice: format!("{email} was already added; it takes the other account's place."),
        });
    }
    let before = accounts.find(id).map(|account| account.email.clone());
    let notice = match before.filter(|before| !before.eq_ignore_ascii_case(&email)) {
        Some(before) => format!("Signed in as {email}, in place of {before}."),
        None => format!("Signed in to {email} again."),
    };
    accounts.renew(id, email, signed_in.plan)?;
    let id = id.to_owned();
    Ok(SignedIn { id, notice })
}
