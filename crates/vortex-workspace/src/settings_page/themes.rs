//! The themes of a mode as small pictures of themselves, to pick by looks.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Hsla, SharedString, TestSupportExt,
    component::{
        ActiveTheme, ThemeConfig, ThemeMode, ThemeRegistry, h_flex, theme::try_parse_color, v_flex,
    },
    div, px,
};
use serde_json::Value;
use vortex_chat::scale::ScaledText as _;

use super::{
    SettingsPage,
    rows::{Row, Setting, as_text},
};

const CARD: (f32, f32) = (132., 64.);

pub(super) fn cards(row: &Row, mode: ThemeMode, cx: &Context<SettingsPage>) -> AnyElement {
    let chosen = as_text(&row.value);
    let themes = ThemeRegistry::global(cx).sorted_themes();
    let cards = themes
        .into_iter()
        .filter(|theme| theme.mode == mode)
        .map(|theme| card(theme, theme.name.as_ref() == chosen, &row.setting, cx));
    h_flex()
        .flex_wrap()
        .gap_2()
        .children(cards)
        .into_any_element()
}

fn card(
    config: &ThemeConfig,
    chosen: bool,
    setting: &Setting,
    cx: &Context<SettingsPage>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (name, setting) = (config.name.clone(), setting.clone());
    let picked = name.clone();
    v_flex()
        .id(SharedString::from(format!("theme-{name}")))
        .test_support()
        .aria_label(name.clone())
        .tab_index(0)
        .gap_1()
        .cursor_pointer()
        .child(picture(config, chosen, cx))
        .child(
            div()
                .w(px(CARD.0))
                .truncate()
                .text_caption()
                .text_color(if chosen {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .child(name),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.change(&setting, Some(Value::String(picked.to_string())), cx);
        }))
}

/// The window in small: its side, its page with a line of text, and the
/// color what matters is drawn in.
fn picture(
    config: &ThemeConfig,
    chosen: bool,
    cx: &Context<SettingsPage>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let color = |text: &Option<SharedString>, other: Hsla| {
        let parsed = text.as_ref().map(|text| try_parse_color(text));
        parsed.and_then(Result::ok).unwrap_or(other)
    };
    let colors = &config.colors;
    let page = color(&colors.background, theme.background);
    let text = color(&colors.foreground, theme.foreground);
    let side = color(&colors.sidebar, page);
    let accent = color(&colors.primary, theme.primary);
    let line = color(&colors.border, theme.border);
    let bar = |width: f32, color: Hsla| div().h(px(4.)).w(px(width)).rounded_full().bg(color);
    h_flex()
        .w(px(CARD.0))
        .h(px(CARD.1))
        .items_stretch()
        .overflow_hidden()
        .rounded(theme.radius)
        .border_2()
        .border_color(if chosen { theme.primary } else { line })
        .bg(page)
        .child(
            div()
                .w(px(24.))
                .h_full()
                .bg(side)
                .border_r_1()
                .border_color(line),
        )
        .child(
            v_flex()
                .flex_1()
                .p_2()
                .gap_1p5()
                .child(bar(60., text))
                .child(bar(40., text.opacity(0.5)))
                .child(bar(28., accent)),
        )
}
