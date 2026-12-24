//! What a page shows around its settings: a sample of the look above them,
//! and below them the way to what is set up elsewhere.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context,
    component::{ActiveTheme as _, button::Button, h_flex},
    div,
};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};
use vortex_settings::Section;

use super::{SettingsPage, SettingsPageEvent, nav::Page, preview};

/// What a search finds the foot of `page` by, in lower case.
pub(super) fn foot_words(page: Page) -> &'static str {
    match page {
        Page::Section(Section::Git) => "commit rules and writer message",
        Page::Section(Section::Remote) => "set up remote control phone pair qr mobile",
        Page::Section(Section::Updates) => "check for updates installed version",
        _ => "",
    }
}

impl SettingsPage {
    pub(super) fn page_lead(page: Page, cx: &Context<Self>) -> Option<AnyElement> {
        let id = match page {
            Page::Section(Section::Appearance) => "settings-preview-appearance",
            Page::Section(Section::Editor) => "settings-preview-editor",
            _ => return None,
        };
        Some(preview::sample(id, cx).into_any_element())
    }

    pub(super) fn page_foot(&self, page: Page, cx: &Context<Self>) -> Option<AnyElement> {
        let scope = self.scope;
        let foot = h_flex().gap_3();
        let foot = match page {
            Page::Section(Section::Git) => foot.child(
                Button::new("settings-commit-rules")
                    .outline()
                    .control()
                    .label("Commit Rules and Writer…")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(SettingsPageEvent::OpenCommitSettings(scope));
                    })),
            ),
            Page::Section(Section::Remote) => foot.child(
                Button::new("settings-pair-phone")
                    .outline()
                    .control()
                    .label("Set Up Remote Control…")
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(SettingsPageEvent::PairPhone);
                    })),
            ),
            Page::Section(Section::Updates) => foot
                .child(
                    div()
                        .text_caption()
                        .text_color(cx.theme().muted_foreground)
                        .child(concat!(
                            "Vortex ",
                            env!("CARGO_PKG_VERSION"),
                            " is installed."
                        )),
                )
                .child(
                    Button::new("settings-check-updates")
                        .outline()
                        .control()
                        .label("Check Now")
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(SettingsPageEvent::CheckForUpdates);
                        })),
                ),
            Page::Harness(index) => return self.harness_note(index, cx),
            Page::Section(_) => return None,
        };
        Some(foot.into_any_element())
    }
}
