//! Asking the user before the agent uses a site off this machine, or gives
//! it files.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, TestSupportExt, Window,
    component::{
        ActiveTheme,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};
use vortex_chat::scale::ScaledButton as _;

use super::Browser;

const WIDTH: f32 = 360.;

/// A question over the page, to be allowed or not.
pub(super) struct Asking {
    /// Of the card, the button that refuses and the one that allows.
    pub ids: [&'static str; 3],
    pub title: String,
    pub detail: String,
    pub decide: fn(&mut Browser, bool, &mut Window, &mut Context<Browser>),
}

impl Browser {
    pub(super) fn render_site_question(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let site = &self.agent.waiting.first()?.site;
        let who = self.agent.who();
        let asking = Asking {
            ids: [
                "browser-site-question",
                "browser-site-deny",
                "browser-site-allow",
            ],
            title: format!("Let {who} use {site}?"),
            detail: format!(
                "{who} wants to open and use pages on {site}. It would see \
                 what you are signed in to there, until this session is closed."
            ),
            decide: Self::decide,
        };
        Some(render(asking, cx))
    }
}

pub(super) fn render(asking: Asking, cx: &Context<Browser>) -> AnyElement {
    let theme = cx.theme();
    let ([card, deny, allow], decide) = (asking.ids, asking.decide);
    let buttons = h_flex()
        .justify_end()
        .gap_2()
        .child(
            Button::new(deny)
                .control()
                .label("Don't allow")
                .on_click(cx.listener(move |this, _, window, cx| decide(this, false, window, cx))),
        )
        .child(
            Button::new(allow)
                .primary()
                .control()
                .label("Allow")
                .on_click(cx.listener(move |this, _, window, cx| decide(this, true, window, cx))),
        );
    let card = v_flex()
        .id(card)
        .test_support()
        .w(px(WIDTH))
        .max_w_full()
        .gap_3()
        .p_4()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .text_color(theme.popover_foreground)
        .shadow_lg()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(asking.title))
        .child(div().text_sm().child(asking.detail))
        .child(buttons);
    div()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .justify_center()
        .items_start()
        .p_4()
        .bg(theme.overlay)
        .child(card)
        .into_any_element()
}
