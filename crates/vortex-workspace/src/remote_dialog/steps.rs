//! The steps of the remote control dialog.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, SharedString, TestSupportExt,
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        clipboard::Clipboard,
        h_flex,
        input::Input,
        switch::Switch,
        v_flex,
    },
    div,
};

use super::{DEPLOY, SetupView, qr};
use crate::remote::{Hub, Status};

const INTRO: &str = "Vortex puts a small relay on your own Cloudflare account (the free plan is enough) and uses it, so nothing of yours goes through anyone else's. It needs Node.js, and the first run downloads Cloudflare's wrangler tool.";
const SHARED_NOTE: &str = "Vortex uses its own relay, which only passes encrypted data between Vortex and your phone and cannot read it.";
const REPLACE_NOTE: &str = "Pairing a new phone replaces this one, which then stops working.";

fn error_line(id: &'static str, error: SharedString, cx: &App) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .text_color(cx.theme().danger)
        .child(error)
}

impl SetupView {
    pub(super) fn render_status(status: Status, cx: &Context<Self>) -> impl IntoElement {
        let text = status.label().unwrap_or("Remote control is off.");
        div()
            .id("remote-status")
            .test_support()
            .aria_label(text)
            .text_color(cx.theme().muted_foreground)
            .child(text)
    }

    /// The deploy commands, with a button that copies them.
    fn deploy_command(cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(theme.muted)
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .child(DEPLOY),
            )
            .child(
                Clipboard::new("remote-copy-deploy")
                    .tooltip("Copy the commands")
                    .value(DEPLOY),
            )
    }

    /// The address field and its Save button.
    fn address_row(&self, cx: &Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
                div()
                    .id("remote-relay-field")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.relay).aria_label("Relay address")),
            )
            .child(
                Button::new("remote-save-relay")
                    .label("Save")
                    .on_click(cx.listener(|this, _, _, cx| this.save_relay(cx))),
            )
    }

    /// Step 1: the relay, deployed to the user's own Cloudflare account or
    /// one they already have.
    pub(super) fn render_relay(&self, cx: &Context<Self>) -> impl IntoElement {
        let hub = self.hub.read(cx);
        let saved = !hub.relay().is_empty();
        let default = hub.uses_default();
        let deploying = hub.deploying();
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let body = v_flex()
            .gap_2()
            .when(default, |this| {
                this.child(div().text_color(muted).child(SHARED_NOTE))
            })
            .when(deploying, |this| this.child(Self::deploying_note(cx)))
            .when(!deploying && saved && !default, |this| {
                this.child(self.saved_note(cx))
                    .children(Self::use_default_button(cx))
            })
            .when(!deploying && !saved, |this| {
                this.child(div().text_color(muted).child(INTRO))
                    .child(Self::deploy_button("Deploy to my Cloudflare account", cx))
            })
            .child(self.manual_toggle(cx, default))
            .when(self.manual, |this| {
                this.child(Self::deploy_command(cx))
                    .child(self.address_row(cx))
            })
            .children(
                self.error
                    .clone()
                    .map(|error| error_line("remote-error", error, cx)),
            );
        step(
            1,
            if default {
                "Relay"
            } else {
                "Put the relay on your Cloudflare account"
            },
            saved,
            body,
            cx,
        )
    }

    /// Back to the relay Vortex comes with, when it comes with one.
    fn use_default_button(cx: &Context<Self>) -> Option<impl IntoElement> {
        if vortex_remote::DEFAULT_RELAY.is_empty() {
            return None;
        }
        Some(
            Button::new("remote-use-default")
                .label("Use Vortex's relay")
                .on_click(cx.listener(|this, _, _, cx| this.use_default(cx))),
        )
    }

    fn deploy_button(label: &'static str, cx: &Context<Self>) -> impl IntoElement {
        Button::new("remote-deploy")
            .primary()
            .label(label)
            .on_click(cx.listener(|this, _, window, cx| this.deploy(window, cx)))
    }

    /// While wrangler runs in the terminal.
    fn deploying_note(cx: &Context<Self>) -> impl IntoElement {
        v_flex()
            .id("remote-deploying")
            .test_support()
            .gap_2()
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("Deploying in the terminal. If it asks, sign in to Cloudflare in your browser. This takes about a minute, and the address is taken from it when it is done."),
            )
            .child(
                Button::new("remote-deploy-stop")
                    .label("Stop waiting")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.hub.update(cx, Hub::stop_deploy);
                    })),
            )
    }

    /// The address kept, with what can be done about it.
    fn saved_note(&self, cx: &Context<Self>) -> impl IntoElement {
        let hub = self.hub.read(cx);
        let old = hub.relay_is_old();
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_2()
            .child(
                div()
                    .id("remote-relay-address")
                    .test_support()
                    .text_color(muted)
                    .child(SharedString::from(hub.relay().to_owned())),
            )
            .when(old, |this| {
                this.child(div().text_color(muted).child(
                    "This Vortex has a newer phone app than the relay. Updating takes the same minute.",
                ))
                .child(Self::deploy_button("Update the relay", cx))
            })
    }

    /// The commands and the address field, for a relay the user already has
    /// or deploys by hand.
    fn manual_toggle(&self, cx: &Context<Self>, default: bool) -> impl IntoElement {
        Button::new("remote-manual")
            .ghost()
            .label(match (self.manual, default) {
                (true, _) => "Hide the address field",
                (false, true) => "Use my own relay",
                (false, false) => "I already have a relay",
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.manual = !this.manual;
                cx.notify();
            }))
    }

    /// Step 2: the setting that turns it on.
    pub(super) fn render_switch(&self, cx: &Context<Self>) -> impl IntoElement {
        let enabled = self.hub.read(cx).enabled();
        let saved = !self.hub.read(cx).relay().is_empty();
        let note = (!saved).then_some("Save the relay's address first.");
        let view = cx.entity().downgrade();
        let switch = Switch::new("remote-enabled")
            .checked(enabled)
            .disabled(!saved && !enabled)
            .label("Remote control")
            .on_click(move |on, _, cx| {
                let _ = view.update(cx, |this, cx| this.turn(*on, cx));
            });
        step(
            2,
            "Turn it on",
            enabled,
            v_flex().gap_2().child(switch).children(
                note.map(|note| div().text_color(cx.theme().muted_foreground).child(note)),
            ),
            cx,
        )
    }

    /// Step 3: the phone.
    pub(super) fn render_pairing(&self, status: Status, cx: &Context<Self>) -> impl IntoElement {
        let link = self.hub.read(cx).link();
        let paired = link.is_some();
        let ready = !matches!(status, Status::Off | Status::NoRelay);
        let muted = cx.theme().muted_foreground;
        let intro = if ready {
            "Create a pairing, then scan its code with the phone's camera, or copy its link and enter it in the phone app."
        } else {
            "Finish the steps above first."
        };
        let warning = "Anyone who scans this code or has its link can follow your sessions and answer their permission requests. Show it only to your own phone, and move the link with Universal Clipboard or AirDrop, not by chat or email.";
        let buttons = self.pairing_buttons(paired, ready, cx);
        step(
            3,
            "Pair your phone",
            paired,
            v_flex()
                .gap_2()
                .child(div().text_color(muted).child(intro))
                .children(link.as_deref().filter(|_| self.show_code).map(qr::code))
                .when(paired && self.show_code, |this| {
                    this.child(div().text_color(muted).child(warning))
                })
                .when(paired, |this| {
                    this.child(div().text_color(muted).child(REPLACE_NOTE))
                })
                .children(
                    self.pair_error
                        .clone()
                        .map(|error| error_line("pairing-error", error, cx)),
                )
                .child(buttons),
            cx,
        )
    }
    fn pairing_buttons(&self, paired: bool, ready: bool, cx: &Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
                Button::new("pairing-create")
                    .label(if paired {
                        "Replace pairing"
                    } else {
                        "Create pairing"
                    })
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, _, cx| this.pair(cx))),
            )
            .when(paired, |this| {
                this.child(
                    Button::new("pairing-show")
                        .label(if self.show_code {
                            "Hide code"
                        } else {
                            "Show code"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_code = !this.show_code;
                            cx.notify();
                        })),
                )
                .when(self.show_code, |this| this.child(copy_link_button(cx)))
                .child(
                    Button::new("pairing-forget")
                        .label("Unpair")
                        .on_click(cx.listener(|this, _, _, cx| this.unpair(cx))),
                )
            })
    }
}

/// Copies the pairing link, for a phone that cannot scan the code. The link
/// is read when pressed, so a replaced pairing is never copied stale.
fn copy_link_button(cx: &Context<SetupView>) -> impl IntoElement + use<> {
    Button::new("pairing-copy")
        .label("Copy link")
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(link) = this.hub.read(cx).link() {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(link));
            }
        }))
}

/// A step: its number, or a check once done, its title and its body.
fn step(
    number: u32,
    title: &'static str,
    done: bool,
    body: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let mark = if done {
        Icon::new(Lucide::CircleCheck)
            .small()
            .text_color(theme.success)
            .into_any_element()
    } else {
        div()
            .w_4()
            .text_center()
            .text_color(theme.muted_foreground)
            .child(number.to_string())
            .into_any_element()
    };
    v_flex()
        .id(("remote-step", number))
        .test_support()
        .gap_2()
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .font_weight(FontWeight::SEMIBOLD)
                .child(mark)
                .child(title),
        )
        .child(div().pl_6().child(body))
        .into_any_element()
}
