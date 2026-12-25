//! What stands over the composer while a usage limit stops messages, and the
//! ways on it offers.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, SharedString, TestSupportExt,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
    },
};

use super::{ChatView, accounts_panel::short_title, trouble::Remedy};
use crate::{backends::title, clock};

/// A strip over the composer that says what stands in the way.
pub(super) fn notice(
    id: &'static str,
    text: String,
    cx: &App,
) -> impl ParentElement + IntoElement + use<> {
    h_flex()
        .id(id)
        .test_support()
        .aria_label(SharedString::from(text.clone()))
        .flex_wrap()
        .justify_between()
        .gap_2()
        .mb_2()
        .px_3()
        .py_1p5()
        .rounded(cx.theme().radius * 2.)
        .border_1()
        .border_color(cx.theme().warning)
        .text_sm()
        .child(text)
}

impl ChatView {
    /// What keeps messages from being answered, over the composer.
    pub(super) fn render_limit_notices(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let notices = [
            self.render_sign_in_notice(cx)
                .map(IntoElement::into_any_element),
            self.render_limit_notice(cx)
                .map(IntoElement::into_any_element),
        ];
        notices.into_iter().flatten().collect()
    }

    /// Shown above the composer while a usage limit stops messages; the
    /// conversation stays readable.
    fn render_limit_notice(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let now = SystemTime::now();
        let limited = self.agent.limit_at(now)?;
        let text = match limited.until {
            Some(until) => format!(
                "Usage limit reached · resets {}",
                clock::reset_label(until, now)
            ),
            None => "Usage limit reached".to_owned(),
        };
        let offers = h_flex()
            .gap_2()
            .children(self.other_model_offer(cx))
            .children(self.wait_offer(now, cx))
            .children(self.limit_offer(now, cx));
        Some(notice("chat-limit", text, cx).child(offers))
    }

    /// Shown above the composer while the agent has no sign-in, so that no
    /// message has to fail to say so; a failed one offers it itself.
    fn render_sign_in_notice(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.agent.is_signed_out() || self.remedy().is_some() {
            return None;
        }
        let text = format!("You're not signed in to {}.", title(self.backend.name()));
        let button = Button::new("chat-sign-in")
            .primary()
            .small()
            .label(Remedy::SignIn.label())
            .on_click(cx.listener(|this, _, window, cx| {
                this.apply_remedy(Remedy::SignIn, window, cx);
            }));
        Some(notice("chat-signed-out", text, cx).child(button))
    }

    /// Whether a limit is one model's, as with a harness that brings models
    /// of several providers, and not the account's.
    pub(super) fn has_limits_by_model(&self) -> bool {
        !self.backend.supports_accounts()
    }

    /// On the usage limit notice where limits go by model: another one goes
    /// on in the same conversation.
    pub(super) fn other_model_offer(&self, cx: &Context<Self>) -> Option<Button> {
        if !self.has_limits_by_model() || self.agent.models().len() < 2 {
            return None;
        }
        Some(
            Button::new("chat-limit-model")
                .small()
                .label("Choose Another Model")
                .on_click(
                    cx.listener(|this, _, window, cx| this.set_models_open(true, window, cx)),
                ),
        )
    }

    /// On the usage limit notice: carry on with the first other account
    /// not known to be limited too, else with another harness.
    pub(super) fn limit_offer(&self, now: SystemTime, cx: &Context<Self>) -> Option<Button> {
        let own = self.backend.name();
        let (agent, id, label) = if let Some((id, email)) = self.other_account(now, cx) {
            let label = format!("Continue with {} · {email}", short_title(own));
            (own, Some(id), label)
        } else {
            let (agent, id) = self.other_harness(now, cx)?;
            (agent, id, format!("Continue in {}", title(agent)))
        };
        Some(
            Button::new("chat-limit-continue")
                .primary()
                .small()
                .label(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.continue_with(agent, id.clone(), window, cx);
                })),
        )
    }

    /// The first other account added for the chat's harness that is not
    /// known to be limited: its id and email.
    fn other_account(&self, now: SystemTime, cx: &App) -> Option<(String, String)> {
        let accounts = self.accounts.read(cx);
        let mut added = accounts.added_for(self.backend.name());
        let other = added.find(|account| {
            self.account.as_deref() != Some(account.id.as_str())
                && self.agent.left_limit_at(&account.id, now).is_none()
                && available(accounts, &account.id, now)
        })?;
        Some((other.id.clone(), other.email.clone()))
    }

    /// Another harness with a sign-in not known to be limited.
    pub(super) fn other_harness(
        &self,
        now: SystemTime,
        cx: &App,
    ) -> Option<(&'static str, Option<String>)> {
        let accounts = self.accounts.read(cx);
        self.offered_agents(cx)
            .into_iter()
            .skip(1)
            .find_map(|agent| available_sign_in(accounts, agent, now))
    }
}

fn available(accounts: &vortex_accounts::Accounts, id: &str, now: SystemTime) -> bool {
    accounts
        .usage(id)
        .and_then(|known| known.usage.limited)
        .is_none_or(|limit| limit.until.is_some_and(|until| until <= now))
}

/// Only use the CLI's own sign-in by default when no accounts have been added.
fn available_sign_in(
    accounts: &vortex_accounts::Accounts,
    agent: &'static str,
    now: SystemTime,
) -> Option<(&'static str, Option<String>)> {
    let mut added = accounts.added_for(agent).peekable();
    if added.peek().is_none() {
        return available(accounts, &vortex_accounts::usual_id(agent), now)
            .then_some((agent, None));
    }
    added
        .find(|account| available(accounts, &account.id, now))
        .map(|account| (agent, Some(account.id.clone())))
}
