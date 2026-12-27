//! Following remote control from a window.

use std::path::{Path, PathBuf};

use gpui_kit::{App, Context, Subscription, Window};
use vortex_chat::{RemoteHarness, SignIn};
use vortex_remote::StartsOn;

use super::Workspace;
use crate::remote;

impl Workspace {
    /// What remote control tells this window: its state for the bars, a
    /// session the phone asked for, and the relay being deployed.
    pub(super) fn follow_remote(window: &mut Window, cx: &mut Context<Self>) -> Vec<Subscription> {
        let mut subscriptions = Vec::new();
        let (handle, workspace) = (window.window_handle(), cx.entity().downgrade());
        remote::hub(cx).update(cx, |hub, _| hub.add_window(handle, workspace));
        // The status bar and the bar's phone button show remote control's state.
        subscriptions.push(cx.observe(&remote::hub(cx), |_, _, cx| cx.notify()));
        // A session the phone asked for, in this window.
        subscriptions.push(cx.subscribe_in(
            &remote::hub(cx),
            window,
            |this, _, event: &remote::StartSession, window, cx| {
                if window.window_handle() == event.window {
                    this.start_phone_chat(event, window, cx);
                }
            },
        ));
        // The phone asked before it sent this, so nothing asks here, where
        // nobody may be.
        subscriptions.push(cx.subscribe_in(
            &remote::hub(cx),
            window,
            |this, _, event: &remote::CloseSession, window, cx| {
                let mut panels = this.chats.iter().map(|tab| &tab.panel);
                let panel = panels.find(|panel| panel.entity_id() == event.chat);
                if let Some(panel) = panel.cloned() {
                    this.close_chat(&panel, window, cx);
                }
            },
        ));
        // Back to the setup once the relay is deployed, where the user left it.
        subscriptions.push(cx.subscribe_in(
            &remote::hub(cx),
            window,
            |_, _, event: &remote::Deployed, window, cx| {
                if window.window_handle() == event.window {
                    Self::open_remote_setup(window, cx);
                }
            },
        ));
        subscriptions
    }

    /// The projects a phone may start a session in: the ones opened last
    /// that are there.
    pub(crate) fn recent_folders(&self) -> Vec<PathBuf> {
        let mut folders = self.folders_to_pick();
        folders.retain(|folder| folder.is_dir());
        folders
    }

    /// The harnesses a session may start on, with the accounts of each.
    pub(crate) fn harnesses(&self, cx: &App) -> Vec<RemoteHarness> {
        vortex_chat::harnesses(&self.backends, self.accounts.read(cx), cx)
    }

    /// What a session a phone starts in `folder` runs on by itself.
    pub(crate) fn starts_on(&self, folder: &Path, cx: &App) -> StartsOn {
        let harness = self.backends.get("").name();
        let account = match self.next_sign_in(folder, harness, cx) {
            Some(SignIn::Added(id)) => id,
            Some(SignIn::Usual) | None => String::new(),
        };
        StartsOn {
            harness: harness.to_owned(),
            account,
        }
    }
}
