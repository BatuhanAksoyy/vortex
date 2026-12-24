//! Resetting a whole page of settings, and taking that back.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context,
    component::{
        ActiveTheme,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div,
};
use serde_json::Value;
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};

use super::{
    SettingsPage,
    nav::Page,
    rows::{Row, Setting},
};

pub(super) struct Undo {
    page: Page,
    /// What each setting was.
    values: Vec<(Setting, Value)>,
}

fn settings(count: usize) -> String {
    match count {
        1 => "1 setting".to_owned(),
        count => format!("{count} settings"),
    }
}

impl SettingsPage {
    /// What takes back the changed ones of `rows`, or what was just taken
    /// back by it.
    pub(super) fn render_reset(
        &self,
        page: Page,
        rows: &[Row],
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(undo) = self.undo.as_ref().filter(|undo| undo.page == page) {
            let told = format!("Reset {}.", settings(undo.values.len()));
            let told = div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(told);
            let undo = Button::new("settings-undo")
                .outline()
                .control()
                .label("Undo")
                .on_click(cx.listener(|this, _, _, cx| this.undo_reset(cx)));
            return Some(h_flex().gap_2().child(told).child(undo).into_any_element());
        }
        let changed = rows.iter().filter(|row| row.set_here && row.editable);
        let values: Vec<_> = changed
            .map(|row| (row.setting.clone(), row.value.clone()))
            .collect();
        if values.is_empty() {
            return None;
        }
        let button = Button::new("settings-reset")
            .ghost()
            .control()
            .label(format!("Reset {}", settings(values.len())))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.reset_all(page, values.clone(), cx);
            }));
        Some(button.into_any_element())
    }

    fn reset_all(&mut self, page: Page, values: Vec<(Setting, Value)>, cx: &mut Context<Self>) {
        for (setting, _) in &values {
            self.change(setting, None, cx);
        }
        self.undo = Some(Undo { page, values });
        cx.notify();
    }

    fn undo_reset(&mut self, cx: &mut Context<Self>) {
        let Some(undo) = self.undo.take() else {
            return;
        };
        for (setting, value) in undo.values {
            self.change(&setting, Some(value), cx);
        }
    }
}
