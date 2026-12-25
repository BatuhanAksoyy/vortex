//! Signing in to a provider of a harness that keeps its own accounts, such as
//! `OpenCode`: the page opens in the browser and the harness finishes the
//! sign-in, so Vortex keeps no account of its own.

use gpui_kit::{AppContext as _, Context, Task, Window};
use vortex_agent::Provider;

use super::{ChatEvent, ChatView, accounts_state::PendingSignIn};

impl ChatView {
    /// Resume on the new credentials without interrupting an active turn.
    pub fn provider_signed_in(&mut self, agent: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.backend.name() == agent && !self.backend.supports_accounts() {
            self.restart_when_idle("Reconnected after sign-in", window, cx);
            if std::mem::take(&mut self.accounts_panel.then_try_again) {
                self.set_accounts_open(false, cx);
                self.try_again(window, cx);
            }
        }
    }

    /// Reads which providers the harness signs in to, when the panel opens.
    pub(super) fn read_providers(&mut self, cx: &mut Context<Self>) {
        if self.backend.supports_accounts() {
            return;
        }
        let providers = self.backend.providers();
        let task = cx.spawn(async move |this, cx| {
            let read = cx.background_spawn(providers).await;
            let _ = this.update(cx, |this, cx| {
                // Without the list, the terminal still signs in.
                this.accounts_panel.providers = read.unwrap_or_default();
                cx.notify();
            });
        });
        self.accounts_panel.providers_task = Some(task);
    }

    pub(super) fn connect_provider(&mut self, provider: Provider, cx: &mut Context<Self>) {
        if self.accounts_panel.signing_in.is_some() {
            return;
        }
        self.accounts_panel.error = None;
        self.accounts_panel.notice = None;
        let name = provider.name.clone();
        match self.backend.connect_provider(provider) {
            Ok(sign_in) => {
                let url = sign_in.url;
                let opener = open_page(url, cx);
                let signing_in = cx.background_spawn(sign_in.done);
                let done = cx.spawn(async move |this, cx| {
                    let result = signing_in.await;
                    let _ = this.update(cx, |this, cx| this.provider_connected(&name, result, cx));
                });
                self.accounts_panel.signing_in = Some(PendingSignIn::new(None, opener, done));
            }
            Err(error) => {
                self.accounts_panel.error = Some(format!("Cannot sign in: {error:#}"));
            }
        }
        cx.notify();
    }

    fn provider_connected(
        &mut self,
        name: &str,
        result: anyhow::Result<vortex_agent::Account>,
        cx: &mut Context<Self>,
    ) {
        self.accounts_panel.signing_in = None;
        match result {
            Ok(_) => {
                self.accounts_panel.notice = Some(format!("Signed in to {name}."));
                cx.emit(ChatEvent::ProviderSignedIn(self.backend.name()));
            }
            Err(error) => {
                self.accounts_panel.error = Some(format!("The sign-in failed: {error:#}"));
            }
        }
        cx.notify();
    }
}

/// Opens the sign-in page in the browser once the harness has it, and keeps
/// its address for the panel's button.
pub(super) fn open_page(
    url: async_channel::Receiver<String>,
    cx: &mut Context<ChatView>,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let Ok(url) = url.recv().await else {
            return;
        };
        cx.update(|cx| cx.open_url(&url));
        let _ = this.update(cx, |this, cx| {
            if let Some(pending) = &mut this.accounts_panel.signing_in {
                pending.page = Some(url);
            }
            cx.notify();
        });
    })
}
