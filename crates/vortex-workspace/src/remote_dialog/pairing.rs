//! The last step of the dialog: pairing a phone through an invitation, from
//! the code on the screen to the user's yes.

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, SharedString, TestSupportExt,
    component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
};

use super::{
    SetupView, qr,
    steps::{error_line, step},
};
use crate::remote::{End, InviteView, Phase, Status};

const SCAN: &str =
    "Scan the code with the phone's camera, or copy its link and enter it in the phone app.";
const WARNING: &str = "Anyone who scans this code or has its link in the next minutes can ask to pair, and you decide whether they may. Show it only to your own phone, and move the link with Universal Clipboard or AirDrop, not by chat or email.";
const REPLACE_NOTE: &str = "Pairing another phone replaces this one, once you allow the new one.";

/// "4:32".
fn clock(left: Duration) -> String {
    let seconds = left.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl SetupView {
    /// Step 3: the phone.
    pub(super) fn render_pairing(&self, status: Status, cx: &Context<Self>) -> impl IntoElement {
        let hub = self.hub.read(cx);
        let paired = hub.paired();
        let ready = !matches!(status, Status::Off | Status::NoRelay);
        let invitation = hub.invitation();
        let muted = cx.theme().muted_foreground;
        let body = match &invitation {
            Some(view) => self.invitation_body(view, cx),
            None => div()
                .text_color(muted)
                .child(if ready {
                    "Create an invitation, then let the phone use it."
                } else {
                    "Finish the steps above first."
                })
                .into_any_element(),
        };
        let ended = invitation.as_ref().and_then(|view| match &view.phase {
            Phase::Ended(end) => Some(end.clone()),
            _ => None,
        });
        let live = invitation
            .as_ref()
            .is_some_and(|view| !matches!(view.phase, Phase::Ended(_)));
        step(
            3,
            "Pair your phone",
            paired,
            v_flex()
                .gap_2()
                .child(body)
                .children(ended.map(|end| end_line(&end, cx)))
                .when(paired && !live, |this| {
                    this.child(div().text_color(muted).child(REPLACE_NOTE))
                })
                .children(
                    self.pair_error
                        .clone()
                        .map(|error| error_line("pairing-error", error, cx)),
                )
                .when(!live, |this| {
                    this.child(Self::pairing_buttons(paired, ready, cx))
                }),
            cx,
        )
    }

    fn invitation_body(&self, view: &InviteView, cx: &Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        match &view.phase {
            Phase::Open | Phase::Scanned => v_flex()
                .gap_2()
                .child(div().text_color(muted).child(SCAN))
                .children(
                    view.link
                        .as_deref()
                        .filter(|_| self.show_code)
                        .map(qr::code),
                )
                .when(self.show_code, |this| {
                    this.child(div().text_color(muted).child(WARNING))
                })
                .child(div().text_color(muted).child(Self::invitation_state(view)))
                .child(self.invitation_buttons(cx))
                .into_any_element(),
            Phase::Asked { name, code } => Self::asked_body(name, code, view.online, cx),
            Phase::Allowed => Self::allowed_body(cx),
            Phase::Ended(_) => div().into_any_element(),
        }
    }

    /// A phone asks: who it says it is, and the code both screens show.
    fn asked_body(name: &str, code: &str, online: bool, cx: &Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
                .id("pairing-asked")
                .test_support()
                .gap_2()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{name} asks to pair.")),
                )
                .child(
                    div()
                        .id("pairing-compare")
                        .test_support()
                        .aria_label(SharedString::from(code.to_owned()))
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SharedString::from(code.to_owned())),
                )
                .child(div().text_color(muted).child(
                    "Allow it only if the phone in your hand shows the same code. A name is whatever the phone says it is.",
                ))
                .when(!online, |this| {
                    this.child(div().text_color(muted).child("Reaching the relay… Allow is there once it is."))
                })
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("pairing-allow")
                                .primary()
                                .label("Allow")
                                .disabled(!online)
                                .on_click(cx.listener(|this, _, _, cx| this.allow(cx))),
                        )
                        .child(
                            Button::new("pairing-deny")
                                .label("Deny")
                                .on_click(cx.listener(|this, _, _, cx| this.deny(cx))),
                        ),
                )
                .into_any_element()
    }

    /// Nothing to press: the phone has the grant or will not, and the wait
    /// ends by itself, since cancelling could strand a phone that took it.
    fn allowed_body(cx: &Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_color(muted)
                    .child("Allowed. Waiting for the phone to connect."),
            )
            .into_any_element()
    }

    /// What the invitation is doing, and how long it has.
    fn invitation_state(view: &InviteView) -> String {
        let phone = if matches!(view.phase, Phase::Scanned) {
            "A phone opened it and has not asked yet. "
        } else {
            ""
        };
        let relay = if view.online {
            ""
        } else {
            "Reaching the relay… "
        };
        format!("{phone}{relay}It lasts another {}.", clock(view.left))
    }

    fn invitation_buttons(&self, cx: &Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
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
                Button::new("pairing-cancel")
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_invite(cx))),
            )
    }

    fn pairing_buttons(paired: bool, ready: bool, cx: &Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
                Button::new("pairing-create")
                    .label(if paired {
                        "Pair another phone"
                    } else {
                        "Create invitation"
                    })
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, _, cx| this.pair(cx))),
            )
            .when(paired, |this| {
                this.child(
                    Button::new("pairing-forget")
                        .label("Unpair")
                        .on_click(cx.listener(|this, _, _, cx| this.unpair(cx))),
                )
            })
    }
}

fn end_line(end: &End, cx: &Context<SetupView>) -> impl IntoElement + use<> {
    div()
        .id("pairing-ended")
        .test_support()
        .text_color(cx.theme().warning)
        .child(end.says())
}

/// Copies the invitation's link, for a phone that cannot scan the code. It is
/// read when pressed, so an invitation that has ended is never copied.
fn copy_link_button(cx: &Context<SetupView>) -> impl IntoElement + use<> {
    Button::new("pairing-copy")
        .label("Copy link")
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(link) = this.hub.read(cx).link() {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(link));
            }
        }))
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{Bounds, TestAppContext, WeakEntity, WindowBounds, WindowOptions, px, size};
    use vortex_remote::{Event, invite::Claim};

    use super::*;
    use crate::remote::{self, Hub};

    /// The base64 of sixteen bytes that are all `3`.
    const NONCE: &str = "AwMDAwMDAwMDAwMDAwMDAw";

    #[gpui_kit::test]
    fn a_request_shows_who_asks_and_the_code_and_allowing_hands_over_a_pairing(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            remote::init(cx);
        });
        let dir = tempfile::tempdir().expect("data");
        let hub = cx.update(|cx| remote::hub(cx));
        let data = dir.path().to_path_buf();
        hub.update(cx, |hub, cx| hub.use_data_dir(data, cx));
        hub.update(cx, |hub, cx| hub.set_relay("http://127.0.0.1:1", cx))
            .expect("relay");
        hub.update(cx, Hub::create_invite).expect("invitation");
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                gpui_kit::Point::default(),
                size(px(900.), px(1200.)),
            ))),
            ..Default::default()
        };
        let shared = hub.clone();
        let (window, _) = cx.update(|cx| {
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| SetupView::new(shared, WeakEntity::new_invalid(), window, cx))
            })
            .expect("window")
        });
        hub.update(cx, |hub, cx| {
            hub.on_invite_event(&Event::Connected, cx);
            hub.on_invite_event(&Event::PhoneJoined, cx);
            let claim = Claim::PairClaim {
                name: "Pixel".into(),
                nonce: NONCE.into(),
            };
            hub.on_invite_event(&Event::Message(claim), cx);
        });
        cx.run_until_parked();
        let code = hub.read_with(cx, |hub, _| match hub.invitation().map(|view| view.phase) {
            Some(remote::Phase::Asked { code, .. }) => code,
            other => panic!("not asked: {other:?}"),
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("pairing-asked").is_some(),
                "the request is shown"
            );
            assert_eq!(
                window.find_all_by_label(&code).len(),
                1,
                "with the code to compare"
            );
            assert!(
                window.try_find("pairing-create").is_none(),
                "nothing else to press"
            );
            window.click("pairing-allow", cx);
        })
        .expect("window");
        cx.run_until_parked();
        let phase = hub.read_with(cx, |hub, _| hub.invitation().map(|view| view.phase));
        assert_eq!(phase, Some(remote::Phase::Allowed));
    }
}
