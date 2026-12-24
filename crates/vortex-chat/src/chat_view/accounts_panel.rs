//! The account button in the header and the panel it opens: the accounts
//! Vortex knows, under the harness each signs in to, which one the chat runs
//! with, and adding another. Picking another harness's account hands the
//! conversation over to it. Drawn like the usage panel beside it.

use std::time::SystemTime;

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, Context, FontWeight, Hsla, Rems, SharedString, TestSupportExt, WeakEntity,
    component::{
        ActiveTheme, Icon, IconName, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        popover::Popover,
        tooltip::Tooltip,
        v_flex,
    },
    div, px, rems,
};

mod remove_menu;
mod row_usage;
mod rows;
mod sign_ins;

use rows::{Group, Row};

use super::{ChatEvent, ChatView};
use crate::{
    backends::title,
    scale::{ScaledButton as _, ScaledText as _},
    transcript::Status,
};

const PANEL_WIDTH: f32 = 280.;
const TRIGGER_MAX_WIDTH: Rems = rems(21.4);

/// The harness's name where room is short.
fn short_title(agent: &str) -> &str {
    title(agent).trim_end_matches(" Code")
}

/// What the panel shows, copied out of the view each render.
struct Shown {
    /// The chat's own harness first.
    groups: Vec<Group>,
    agent: &'static str,
    /// `None` while the chat runs with the usual sign-in.
    current: Option<String>,
    supports_accounts: bool,
    /// How a harness that keeps its own accounts signs one in, at a terminal.
    sign_in_command: Option<String>,
    /// The providers it signs in to through the browser.
    providers: Vec<vortex_agent::Provider>,
    /// A turn is running; switching would cut it off.
    status: Status,
    signing_in: bool,
    error: Option<String>,
    notice: Option<String>,
    /// Other harnesses whose CLI is missing.
    missing: Vec<&'static str>,
}

impl ChatView {
    pub(super) fn account_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shown = self.shown_accounts(cx);
        let trigger = Button::new("chat-account")
            .ghost()
            .control_fitted(
                gpui_kit::assets::IconName::User,
                self.current_account_label(cx),
                self.fit.is_compact(),
            )
            .max_w(TRIGGER_MAX_WIDTH)
            .tooltip(self.said_when_compact(&self.current_account_label(cx), "Accounts"));
        let view = cx.entity().downgrade();
        let opener = view.clone();
        Popover::new("chat-account-popover")
            .anchor(Anchor::TopRight)
            .trigger(trigger)
            .open(self.accounts_panel.open)
            .on_open_change(move |open, _, cx| {
                let _ = opener.update(cx, |view, cx| view.set_accounts_open(*open, cx));
            })
            .content(move |_, _, cx| panel(&shown, &view, cx))
    }

    /// The harness and the account in use, e.g. "Codex · dev@example.com";
    /// its plan shows in the panel. The harness is named since one person's
    /// accounts on two of them often share an address. An added account is
    /// named as its sign-in reported it: every account shares one Claude Code
    /// profile, whose account details describe whichever signed in last.
    fn current_account_label(&self, cx: &App) -> String {
        let email = match &self.account {
            Some(id) => (self.accounts.read(cx).find(id))
                .map_or_else(|| id.clone(), |account| account.email.clone()),
            None => {
                (self.agent.account()).map_or_else(String::new, |account| account.email.clone())
            }
        };
        let harness = short_title(self.backend.name());
        if self.is_signed_out() {
            return format!("{harness} · signed out");
        }
        if email.is_empty() {
            format!("{harness} account")
        } else {
            format!("{harness} · {email}")
        }
    }

    /// On the usage limit notice: carry on with the first other account
    /// not known to be limited too, else with another harness.
    pub(super) fn limit_offer(&self, now: SystemTime, cx: &Context<Self>) -> Option<Button> {
        let accounts = self.accounts.read(cx);
        let mut added = accounts.added_for(self.backend.name());
        let other = added.find(|account| {
            self.account.as_deref() != Some(account.id.as_str())
                && self.agent.left_limit_at(&account.id, now).is_none()
                && available(accounts, &account.id, now)
        });
        let (agent, id, label) = if let Some(account) = other {
            let harness = short_title(self.backend.name());
            let label = format!("Continue with {harness} · {}", account.email);
            (self.backend.name(), Some(account.id.clone()), label)
        } else {
            let (agent, id) = self
                .offered_agents(cx)
                .into_iter()
                .skip(1)
                .find_map(|agent| available_sign_in(accounts, agent, now))?;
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

    fn shown_accounts(&self, cx: &App) -> Shown {
        let panel = &self.accounts_panel;
        Shown {
            groups: rows::groups(self, cx),
            agent: self.backend.name(),
            current: self.account.clone(),
            supports_accounts: self.backend.supports_accounts(),
            sign_in_command: self.backend.sign_in_command(),
            providers: panel.providers.clone(),
            status: self.status(),
            signing_in: panel.signing_in.is_some(),
            error: panel.error.clone(),
            notice: panel.notice.clone(),
            missing: self.missing_agents(cx),
        }
    }
}

fn panel(shown: &Shown, view: &WeakEntity<ChatView>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    v_flex()
        .id("chat-account-panel")
        .test_support()
        .w(px(PANEL_WIDTH))
        .gap_1()
        .text_sm()
        .child("Accounts")
        .when(shown.current.is_none() && shown.supports_accounts, |this| {
            this.child(message(
                "chat-account-usual",
                &format!(
                    "Using your default {} sign-in. Accounts you add here are used instead.",
                    title(shown.agent)
                ),
                muted,
            ))
        })
        .children(
            shown
                .groups
                .iter()
                .map(|group| render_group(group, shown, view, cx)),
        )
        .children(
            (shown.missing.iter()).map(|agent| super::install_card::missing_row(agent, view, cx)),
        )
        .child(div().my_1().h_px().bg(theme.border))
        .children(
            shown
                .error
                .as_deref()
                .map(|text| message("chat-account-error", text, theme.danger)),
        )
        .children(
            shown
                .notice
                .as_deref()
                .map(|text| message("chat-account-notice", text, muted)),
        )
        .child(add_control(shown, view, cx))
        .children(sign_ins::provider_buttons(shown, view))
        .children(sign_ins::terminal_sign_in(shown, view))
}

/// A harness's accounts under its name, when there are several harnesses;
/// another harness with none offers its usual sign-in.
fn render_group(
    group: &Group,
    shown: &Shown,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let several = shown.groups.len() > 1;
    v_flex()
        .gap_1()
        .when(several, |this| {
            this.child(
                div()
                    .mt_1()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(title(group.agent).to_owned()),
            )
        })
        .children(
            group
                .rows
                .iter()
                .map(|row| account_row(row, shown, view, cx)),
        )
        .children(sign_ins::group_sign_in(group, view))
}

fn account_row(
    row: &Row,
    shown: &Shown,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let current = row.agent == shown.agent && shown.current == row.account;
    // The default row can switch a chat away from an added account; another
    // harness's rows can also start a handoff.
    let switchable = !current || shown.status == Status::Ended;
    let (agent, account) = (row.agent, row.account.clone());
    let (view, busy) = (view.clone(), shown.status == Status::Running);
    h_flex()
        .id(SharedString::from(format!("chat-account-{}", row.id)))
        .test_support()
        .aria_label(SharedString::from(row.name.clone()))
        .aria_selected(current)
        .gap_2()
        .px_1()
        .py_1p5()
        .rounded(theme.radius)
        // Marked by its background and name alone, so no row keeps room
        // for a mark.
        .when(current, |this| this.bg(theme.list_active))
        .child(row_text(row, current, cx))
        .when(row.account.is_some(), |this| {
            this.relative()
                .child(remove_menu::cover(&row.id, current, &view))
        })
        .when(switchable && !busy, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(theme.accent))
                .on_click(move |_, window, cx| {
                    let _ = view.update(cx, |view, cx| {
                        view.set_accounts_open(false, cx);
                        view.pick_account(agent, account.clone(), window, cx);
                    });
                })
        })
        .when(switchable && busy, |this| {
            this.text_color(theme.muted_foreground)
                .tooltip(|window, cx| {
                    Tooltip::new("Switch when the agent has finished").build(window, cx)
                })
        })
}

/// The row's name, detail and usage.
fn row_text(row: &Row, current: bool, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    v_flex()
        .flex_1()
        .min_w_0()
        .child(
            h_flex()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(current, |name| name.font_weight(FontWeight::SEMIBOLD))
                        .child(row.name.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(row.detail.clone()),
                ),
        )
        .child(row_usage::render(&row.id, row.usage.as_ref(), cx))
}

fn add_control(shown: &Shown, view: &WeakEntity<ChatView>, cx: &App) -> gpui_kit::AnyElement {
    let view = view.clone();
    if shown.signing_in {
        return h_flex()
            .gap_2()
            .justify_between()
            .child(div().flex_1().min_w_0().child(message(
                "chat-account-waiting",
                "Finish signing in in your browser.",
                cx.theme().muted_foreground,
            )))
            .child(
                Button::new("chat-account-cancel")
                    .ghost()
                    .small()
                    .flex_none()
                    .label("Cancel")
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, ChatView::cancel_sign_in);
                    }),
            )
            .into_any_element();
    }
    let several = shown.groups.len() > 1;
    let buttons = shown
        .groups
        .iter()
        .filter(|group| group.can_add)
        .map(|group| {
            let (agent, view) = (group.agent, view.clone());
            // The chat's own harness keeps the plain id.
            let id: SharedString = if agent == shown.agent {
                "chat-account-add".into()
            } else {
                format!("chat-account-add-{agent}").into()
            };
            let label: SharedString = if several {
                format!("Add {} account", title(agent)).into()
            } else {
                "Add account".into()
            };
            Button::new(id)
                .ghost()
                .row_labelled(Icon::new(IconName::Plus), label)
                .on_click(move |_, window, cx| {
                    let _ = view.update(cx, |view, cx| view.add_account(agent, window, cx));
                })
        });
    v_flex().children(buttons).into_any_element()
}

/// A status line, found in tests by its text.
fn message(id: &'static str, text: &str, color: Hsla) -> impl IntoElement + use<> {
    div()
        .id(id)
        .test_support()
        .aria_label(SharedString::from(text.to_owned()))
        .text_caption()
        .text_color(color)
        .child(text.to_owned())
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
