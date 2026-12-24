//! The window's frame around the pages: the activity bar on its side of
//! the panels and chats, the settings dialog over them, and the status bar.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Window,
    component::{h_flex, status_bar::StatusBar},
};

use super::{Workspace, browsers::Slot};
use crate::config;

impl Workspace {
    /// The activity bar on its side of the panels and chats, and the
    /// settings dialog over them while it is open.
    pub(super) fn render_body(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let right = config::window_settings(self.shown_root.as_deref(), cx)
            .layout
            .side_panel
            == vortex_settings::Side::Right;
        let bar = self.render_activity_bar(window, cx);
        let main = gpui_kit::div()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.render_work(window, cx));
        let (before, after) = if right { (None, bar) } else { (bar, None) };
        h_flex()
            .flex_1()
            .min_h_0()
            .children(before)
            .child(main)
            .children(after)
            .children(self.render_settings_dialog(window, cx))
    }

    pub(super) fn render_status_bar(
        &self,
        root: &Path,
        active_file: Option<String>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        // The panels' buttons at the end under the chats, away from the
        // side panel.
        let toggles = self.render_aside_toggles(Slot::Status, cx);
        let (first, last) = if self.side_on_right(cx) {
            (toggles.map(IntoElement::into_any_element), None)
        } else {
            (None, toggles.map(IntoElement::into_any_element))
        };
        let editor = self.project(cx).map(|it| it.read(cx).active_editor(cx));
        let status = editor.and_then(|editor| editor.read(cx).status(cx));
        StatusBar::new()
            .when_some(first, StatusBar::left)
            .left(self.process_meter.clone())
            .left(root.display().to_string())
            .right(active_file.unwrap_or_default())
            .when_some(status, StatusBar::right)
            .when_some(self.shown_cli_version(cx), |bar, version| {
                bar.right(version)
            })
            .when_some(last, StatusBar::right)
    }
}
