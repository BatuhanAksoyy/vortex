//! The panel's buttons that sign in, for a harness that keeps its own
//! accounts.

use gpui_kit::{
    SharedString, WeakEntity,
    component::{
        Icon, IconName,
        button::{Button, ButtonVariants},
    },
};

use super::{ChatEvent, ChatView, Shown, rows::Group};
use crate::{backends::title, scale::ScaledButton as _};

/// One button per provider the harness signs in to through the browser.
pub(super) fn provider_buttons(shown: &Shown, view: &WeakEntity<ChatView>) -> Vec<Button> {
    if shown.signing_in {
        return Vec::new();
    }
    shown
        .providers
        .iter()
        .map(|provider| {
            // A provider with several ways to sign in names which.
            let several = shown
                .providers
                .iter()
                .filter(|other| other.id == provider.id)
                .count()
                > 1;
            let label: SharedString = if several {
                format!("Sign in with {} ({})", provider.name, provider.method).into()
            } else {
                format!("Sign in with {}", provider.name).into()
            };
            let (view, provider) = (view.clone(), provider.clone());
            Button::new(SharedString::from(format!(
                "chat-provider-{}-{}",
                provider.id, provider.method
            )))
            .ghost()
            .row_labelled(Icon::new(IconName::Plus), label)
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |view, cx| view.connect_provider(provider.clone(), cx));
            })
        })
        .collect()
}

/// Signing in at the harness's own terminal command, for one whose accounts
/// Vortex cannot add itself.
pub(super) fn terminal_sign_in(shown: &Shown, view: &WeakEntity<ChatView>) -> Option<Button> {
    let agent = shown.agent;
    let command = shown.sign_in_command.clone()?;
    let view = view.clone();
    let label = if shown.providers.is_empty() {
        "Sign in in terminal"
    } else {
        "Other providers in terminal"
    };
    Some(
        Button::new("chat-account-add-in-terminal")
            .ghost()
            .row_labelled(Icon::new(IconName::Plus), label)
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.set_accounts_open(false, cx);
                    cx.emit(ChatEvent::RunInTerminal {
                        agent,
                        command: command.clone(),
                    });
                });
            }),
    )
}

/// The sign-in of another harness, which keeps its accounts itself, under
/// its name in the panel.
pub(super) fn group_sign_in(group: &Group, view: &WeakEntity<ChatView>) -> Option<Button> {
    let agent = group.agent;
    let command = group.sign_in_command.clone()?;
    let view = view.clone();
    let label = format!("Sign in to {} in terminal", title(group.agent));
    Some(
        Button::new(SharedString::from(format!(
            "chat-account-sign-in-{}",
            group.agent
        )))
        .ghost()
        .row_labelled(Icon::new(IconName::Plus), label)
        .on_click(move |_, _, cx| {
            let _ = view.update(cx, |view, cx| {
                view.set_accounts_open(false, cx);
                cx.emit(ChatEvent::RunInTerminal {
                    agent,
                    command: command.clone(),
                });
            });
        }),
    )
}
