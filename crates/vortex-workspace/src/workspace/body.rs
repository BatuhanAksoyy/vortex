//! The window's frame around the pages: the activity bar on its side of
//! the panels and chats, the settings dialog over them, and the status bar.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Window,
    component::{h_flex, status_bar::StatusBar},
    div,
};

use super::{Workspace, browsers::Slot};
use crate::{config, side_panel::Page};

/// The project's folder has its place in the status bar from this width on,
/// beside an open file's.
const FOLDER_REMS: f32 = 78.;
/// The same for the open file, or for the folder without one.
const FILE_REMS: f32 = 58.;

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
        let main = div()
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

    /// As the window narrows, first the project's folder goes, which the
    /// title bar names too, then the open file's, whose tab does: the
    /// buttons and the cursor's place stay whole.
    pub(super) fn render_status_bar(
        &self,
        root: &Path,
        active_file: Option<String>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        // The panels' buttons at the end under the chats, away from the
        // side panel.
        let toggles = self.render_aside_toggles(Slot::Status, cx);
        let (first, last) = if self.side_on_right(cx) {
            (toggles.map(IntoElement::into_any_element), None)
        } else {
            (None, toggles.map(IntoElement::into_any_element))
        };
        let width = &self.arranging.status_bar;
        // What the status is of has to be in sight.
        let editing = self.side_open() && self.side_panel.page != Page::Git;
        let editor = (self.project(cx).filter(|_| editing)).map(|it| it.read(cx).active_editor(cx));
        let status = editor.and_then(|editor| editor.read(cx).status(cx));
        let file = active_file.filter(|_| editing && !width.under(FILE_REMS, cx));
        let folder_needs = if status.is_some() {
            FOLDER_REMS
        } else {
            FILE_REMS
        };
        let folder = (!width.under(folder_needs, cx)).then(|| root.display().to_string());
        let bar = StatusBar::new()
            .when_some(first, StatusBar::left)
            .left(self.process_meter.clone())
            .when_some(folder, StatusBar::left)
            .when_some(file, StatusBar::right)
            .when_some(status, StatusBar::right)
            .when_some(self.shown_cli_version(cx), |bar, version| {
                bar.right(version)
            })
            .when_some(last, StatusBar::right);
        div()
            .relative()
            .flex_none()
            .child(width.measure(cx.entity_id()))
            .child(bar)
    }
}
