//! The dialog that sets remote control up: the relay it goes through, turning
//! it on, and pairing a phone, each step saying what it needs and whether it
//! is done.

mod pairing;
mod qr;
mod steps;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, SharedString, Subscription, TestSupportExt, WeakEntity, Window,
    component::{
        WindowExt as _,
        button::Button,
        input::{InputEvent, InputState},
        v_flex,
    },
};

use crate::{
    remote::{self, Hub, Status},
    workspace::Workspace,
};

/// What deploys the relay, as `web/README.md` says.
const DEPLOY: &str = "cd web && npm install && npx wrangler login && npm run deploy";

pub fn open(window: &mut Window, workspace: WeakEntity<Workspace>, cx: &mut App) {
    let hub = remote::hub(cx);
    let view = cx.new(|cx| SetupView::new(hub, workspace, window, cx));
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title("Remote control")
            .child(view.clone())
            .footer(
                Button::new("remote-close")
                    .label("Close")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .on_ok(|_, _, _| false)
    });
}

struct SetupView {
    hub: Entity<Hub>,
    workspace: WeakEntity<Workspace>,
    relay: Entity<InputState>,
    /// Whether the address field is shown, for a relay the user already has.
    manual: bool,
    error: Option<SharedString>,
    pair_error: Option<SharedString>,
    /// The code carries the invitation's secret, so it is shown only when
    /// asked for or just made.
    show_code: bool,
    _subscriptions: Vec<Subscription>,
}

impl SetupView {
    fn new(
        hub: Entity<Hub>,
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // The field is for a relay of the user's own; the default is not typed.
        let kept = if hub.read(cx).uses_default() {
            String::new()
        } else {
            hub.read(cx).relay().to_owned()
        };
        let relay = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("https://vortex-remote.example.workers.dev")
                .default_value(kept)
        });
        let subscriptions = vec![
            cx.observe(&hub, |_, _, cx| cx.notify()),
            cx.subscribe_in(&relay, window, |this, _, event, _, cx| match event {
                InputEvent::PressEnter { .. } => this.save_relay(cx),
                InputEvent::Change => {
                    this.error = None;
                    cx.notify();
                }
                _ => {}
            }),
        ];
        Self {
            hub,
            workspace,
            relay,
            manual: false,
            error: None,
            pair_error: None,
            show_code: false,
            _subscriptions: subscriptions,
        }
    }

    fn status(&self, cx: &App) -> Status {
        self.hub.read(cx).status()
    }

    fn save_relay(&mut self, cx: &mut Context<Self>) {
        let typed = self.relay.read(cx).value();
        let saved = self.hub.update(cx, |hub, cx| hub.set_relay(&typed, cx));
        self.error = saved.err().map(|error| format!("{error:#}").into());
        cx.notify();
    }

    /// Deploys the relay to the user's Cloudflare account, in a terminal
    /// they can watch and answer in.
    fn deploy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = window.window_handle();
        let started = self.hub.update(cx, |hub, cx| hub.start_deploy(handle, cx));
        let ran = started
            .map_err(|error| format!("{error:#}"))
            .and_then(|command| {
                let run = |workspace: &mut Workspace, cx: &mut Context<Workspace>| {
                    workspace.run_in_terminal(command, None, window, cx)
                };
                match self.workspace.update(cx, run) {
                    Ok(result) => result.map_err(str::to_owned),
                    Err(_) => Err("Vortex's window is gone.".to_owned()),
                }
            });
        match ran {
            // Out of the way, so the terminal can be typed in; the dialog
            // comes back when the address is taken.
            Ok(()) => {
                self.error = None;
                window.close_dialog(cx);
            }
            Err(error) => {
                self.hub.update(cx, Hub::stop_deploy);
                self.error = Some(error.into());
            }
        }
        cx.notify();
    }

    fn use_default(&mut self, cx: &mut Context<Self>) {
        let result = self.hub.update(cx, Hub::use_default);
        self.error = result.err().map(|error| format!("{error:#}").into());
        cx.notify();
    }

    fn turn(&mut self, on: bool, cx: &mut Context<Self>) {
        let result = self.hub.update(cx, |hub, cx| hub.set_enabled(on, cx));
        self.error = result.err().map(|error| format!("{error:#}").into());
        cx.notify();
    }

    fn start_in_projects(&mut self, on: bool, cx: &mut Context<Self>) {
        let result = self
            .hub
            .update(cx, |hub, cx| hub.set_starts_in_projects(on, cx));
        self.error = result.err().map(|error| format!("{error:#}").into());
        cx.notify();
    }

    /// Makes an invitation, and shows its code as it is made.
    fn pair(&mut self, cx: &mut Context<Self>) {
        let result = self.hub.update(cx, Hub::create_invite);
        self.show_code = result.is_ok();
        self.pair_error = result.err().map(|error| format!("{error:#}").into());
        cx.notify();
    }

    fn cancel_invite(&mut self, cx: &mut Context<Self>) {
        self.hub.update(cx, Hub::cancel_invite);
        self.show_code = false;
        cx.notify();
    }

    fn deny(&mut self, cx: &mut Context<Self>) {
        self.hub.update(cx, Hub::deny_invite);
        cx.notify();
    }

    fn allow(&mut self, cx: &mut Context<Self>) {
        let result = self.hub.update(cx, Hub::allow_invite);
        self.pair_error = result.err().map(|error| format!("{error:#}").into());
        cx.notify();
    }

    fn unpair(&mut self, cx: &mut Context<Self>) {
        let result = self.hub.update(cx, Hub::unpair);
        self.show_code = false;
        self.pair_error = result.err().map(|error| format!("{error:#}").into());
        cx.notify();
    }
}

impl Render for SetupView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status(cx);
        v_flex()
            .id("remote-setup")
            .test_support()
            .gap_4()
            .child(Self::render_status(status, cx))
            .child(self.render_relay(cx))
            .child(self.render_switch(cx))
            .child(self.render_pairing(status, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deploy_commands_are_the_ones_the_readme_gives() {
        let readme = include_str!("../../../web/README.md");
        for command in DEPLOY.split(" && ").skip(1) {
            assert!(readme.contains(command), "{command}");
        }
    }
}
