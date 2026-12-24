//! The Git page of a folder that is in no repository: that, and the button
//! that makes it one.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, TestSupportExt,
    component::{
        ActiveTheme, Disableable as _,
        button::{Button, ButtonVariants as _},
        v_flex,
    },
    div,
};
use vortex_chat::scale::ScaledButton as _;

use super::{GitPage, committing::Done};

const NOTE: &str = "This folder is not in a git repository.";

impl GitPage {
    /// `None` in a repository, and while it is not known.
    pub(super) fn render_no_repository(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.repo.read(cx).is_missing() {
            return None;
        }
        let note = div()
            .id("git-no-repository")
            .test_support()
            .aria_label(NOTE)
            .text_color(cx.theme().muted_foreground)
            .child(NOTE);
        let init = Button::new("git-init")
            .primary()
            .control()
            .label("Initialize Repository")
            .disabled(self.write.is_some())
            .on_click(cx.listener(|this, _, window, cx| {
                this.write(window, cx, Done::Staging, vortex_git::init);
            }));
        Some(
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .p_4()
                .text_sm()
                .text_center()
                .child(note)
                .child(init)
                .children(self.render_write_error(cx))
                .into_any_element(),
        )
    }
}
