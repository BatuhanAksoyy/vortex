//! A kept tab whose folder is not there: its drive may not be connected, or
//! the folder was moved. The tab stays until the user closes it, so its
//! session comes back with the folder.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, EventEmitter, FocusHandle, Focusable, SharedString, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
        dock::{BasePanel, Panel, PanelEvent},
        h_flex, v_flex,
    },
    div, rems,
};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};

use crate::{project::folder_name, saved_layout::SavedChat};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingSessionEvent {
    TryAgain,
    Close,
    /// The tab was closed.
    Removed,
}

pub struct MissingSession {
    saved: SavedChat,
    folder: PathBuf,
    focus: FocusHandle,
}

impl MissingSession {
    pub fn new(saved: SavedChat, folder: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            saved,
            folder,
            focus: cx.focus_handle(),
        }
    }

    pub const fn saved(&self) -> &SavedChat {
        &self.saved
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

/// Said wherever something of a folder that is gone was to show.
pub fn not_available(folder: &Path) -> String {
    let name = folder_name(folder);
    format!("{name} is not available at {}.", folder.display())
}

impl EventEmitter<PanelEvent> for MissingSession {}
impl EventEmitter<MissingSessionEvent> for MissingSession {}

impl BasePanel for MissingSession {
    fn panel_name(&self) -> &'static str {
        "MissingSession"
    }

    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(MissingSessionEvent::Removed);
    }
}

impl Panel for MissingSession {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("missing-tab-title")
            .test_support()
            .text_color(cx.theme().muted_foreground)
            .child(format!("{} · Not available", folder_name(&self.folder)))
    }

    /// None, so the tab draws [`Panel::title`].
    fn tab_name(&self, _: &App) -> Option<SharedString> {
        None
    }
}

impl Focusable for MissingSession {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for MissingSession {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let said = SharedString::from(not_available(&self.folder));
        let again = Button::new("missing-again")
            .primary()
            .control()
            .label("Try Again")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingSessionEvent::TryAgain)));
        let close = Button::new("missing-close")
            .ghost()
            .control()
            .label("Close")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingSessionEvent::Close)));
        v_flex()
            .id("missing-session")
            .test_support()
            .aria_label(said.clone())
            .track_focus(&self.focus)
            .size_full()
            .p_6()
            .gap_3()
            .items_center()
            .justify_center()
            .text_center()
            .child(said)
            .child(
                div()
                    .max_w(rems(28.0))
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        "Connect its drive or put the folder back, then try again: \
                         the session goes on where it was.",
                    ),
            )
            .child(h_flex().gap_2().child(again).child(close))
    }
}
