//! What a harness does unasked by the rules the user gave it, as its page
//! lists them under its settings: each in words, with the file that holds
//! it and the way to take it back.

use gpui_kit::prelude::*;
use gpui_kit::{
    AsyncApp, Context, FontWeight, SharedString, TestSupportExt, WeakEntity,
    component::{ActiveTheme as _, button::Button, h_flex, v_flex},
    div,
};
use vortex_agent::{HookScope, StandingRule};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};

use super::SettingsPage;

impl SettingsPage {
    /// `rules` of harness `index`; nothing where the user gave it none.
    pub(super) fn render_allowed(
        index: usize,
        rules: &[StandingRule],
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if rules.is_empty() {
            return None;
        }
        let rows = rules.iter().enumerate();
        let rows = rows.map(|(at, rule)| row(index, at, rule, cx));
        Some(
            v_flex()
                .id("harness-allowed")
                .test_support()
                .w_full()
                .child(
                    div()
                        .pb_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Allowed without asking"),
                )
                .children(rows),
        )
    }

    /// Takes `rule` back, then reads what is left.
    fn forget_rule(&mut self, index: usize, rule: StandingRule, cx: &mut Context<Self>) {
        let Some(backend) = self.harness_backend(index) else {
            return;
        };
        let forgetting = backend.forget_rule(&self.harness_folder, rule);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let forgotten = cx.background_spawn(forgetting).await;
            let _ = this.update(cx, |this, cx| this.rule_forgotten(index, forgotten, cx));
        })
        .detach();
    }

    fn rule_forgotten(
        &mut self,
        index: usize,
        forgotten: anyhow::Result<()>,
        cx: &mut Context<Self>,
    ) {
        match forgotten {
            Ok(()) => self.read_harness(index, cx),
            Err(error) => {
                self.harness_failed(index, &error);
                cx.notify();
            }
        }
    }
}

fn row(
    index: usize,
    at: usize,
    rule: &StandingRule,
    cx: &Context<SettingsPage>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let kept_in = match rule.kept_in {
        Some(HookScope::User) => "All projects",
        Some(HookScope::Project) => "This project",
        Some(HookScope::SharedProject) => "This project, shared with everyone who works on it",
        None => "Set by an administrator",
    };
    let words = capitalized(&vortex_chat::rule_allows(&rule.rule));
    let caption = format!("{kept_in} · {}", rule.rule);
    let remove = rule.kept_in.is_some().then(|| {
        let rule = rule.clone();
        Button::new(("harness-allowed-remove", at))
            .outline()
            .control()
            .flex_none()
            .label("Remove")
            .on_click(cx.listener(move |this, _, _, cx| {
                this.forget_rule(index, rule.clone(), cx);
            }))
    });
    h_flex()
        .id(("harness-allowed-rule", at))
        .test_support()
        .aria_label(SharedString::from(words.clone()))
        .gap_3()
        .py_2()
        .border_b_1()
        .border_color(theme.border)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().text_sm().child(words))
                .child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(caption),
                ),
        )
        .children(remove)
}

fn capitalized(words: &str) -> String {
    let mut chars = words.chars();
    let first = chars.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + chars.as_str()
}
