//! Following remote control from a window.

use gpui_kit::{Context, Subscription, Window};

use super::Workspace;
use crate::remote;

impl Workspace {
    /// What remote control tells this window: its state for the bars, a
    /// session the phone asked for, and the relay being deployed.
    pub(super) fn follow_remote(window: &mut Window, cx: &mut Context<Self>) -> Vec<Subscription> {
        let mut subscriptions = Vec::new();
        // The status bar and the bar's phone button show remote control's state.
        subscriptions.push(cx.observe(&remote::hub(cx), |_, _, cx| cx.notify()));
        // A session the phone asked for, in this window's project.
        subscriptions.push(cx.subscribe_in(
            &remote::hub(cx),
            window,
            |this, _, event: &remote::StartSession, window, cx| {
                if window.window_handle() == event.window {
                    this.start_phone_chat(event, window, cx);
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
}
