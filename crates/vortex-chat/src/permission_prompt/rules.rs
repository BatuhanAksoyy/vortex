//! What "don't ask again" would allow from then on, as the card tells it.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        v_flex,
    },
};
use vortex_agent::Remember;

use super::{PermissionPrompt, line, wording};

/// Characters of a rule shown until it is opened: about two lines.
const SHOWN: usize = 160;

impl PermissionPrompt {
    /// What the rules "don't ask again" would add allow, in words.
    pub(super) fn rules(&self) -> Option<String> {
        match &self.request.remember {
            Some(Remember::Rules(rules) | Remember::RulesEverywhere(rules))
                if !rules.is_empty() =>
            {
                let command = self.request.input["command"].as_str();
                {
                    let allowed = wording::allowed(rules, command);
                    Some(format!("Don't ask again allows {allowed}."))
                }
            }
            _ => None,
        }
    }

    /// The same as the card shows it: a long one cut until it is opened.
    pub(super) fn render_rules(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let rules = self.rules()?;
        let muted = cx.theme().muted_foreground;
        let cut: String = rules.chars().take(SHOWN).collect();
        let cut = cut.lines().take(2).collect::<Vec<_>>().join("\n");
        let long = cut.len() < rules.len();
        let shown = if long && !self.rule_open {
            format!("{}…", cut.trim_end())
        } else {
            rules
        };
        let label = if self.rule_open {
            "Show less"
        } else {
            "Show the whole rule"
        };
        let more = long.then(|| {
            Button::new("permission-rule-more")
                .link()
                .xsmall()
                .label(label)
                .tab_stop(false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.rule_open = !this.rule_open;
                    cx.notify();
                }))
        });
        Some(
            v_flex()
                .items_start()
                .child(line("permission-rule", shown, muted).text_sm())
                .children(more),
        )
    }
}
