//! The tabs whose folder is not there, kept in the layout until it is back.

use std::path::Path;

use gpui_kit::{
    AppContext as _, Context, Entity, Subscription, Window,
    component::{WindowExt as _, dock::PanelId, notification::Notification},
};

use super::Workspace;
use crate::{
    missing_session::{MissingSession, MissingSessionEvent, not_available},
    saved_layout::SavedChat,
};

pub(super) struct MissingTab {
    panel: Entity<MissingSession>,
    _subscription: Subscription,
}

impl Workspace {
    /// A tab that says the folder of `saved` is not there.
    pub(super) fn missing_panel(
        &mut self,
        saved: &SavedChat,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<MissingSession> {
        let panel = cx.new(|cx| MissingSession::new(saved.clone(), folder.to_owned(), cx));
        let subscription = cx.subscribe_in(&panel, window, |this, panel, event, window, cx| {
            let panel = panel.clone();
            match event {
                MissingSessionEvent::TryAgain => this.find_missing(&panel, window, cx),
                MissingSessionEvent::Close => this.close_missing(panel, window, cx),
                MissingSessionEvent::Removed => this.forget_missing(&panel, window, cx),
            }
        });
        self.missing.push(MissingTab {
            panel: panel.clone(),
            _subscription: subscription,
        });
        panel
    }

    pub(super) fn missing_chat_in(&self, id: PanelId, cx: &gpui_kit::App) -> Option<SavedChat> {
        let mut panels = self.missing.iter().map(|tab| &tab.panel);
        let panel = panels.find(|panel| PanelId::from(panel.entity_id()) == id)?;
        Some(panel.read(cx).saved().clone())
    }

    /// Opens the sessions of the folder `tried` waits for, if it is back,
    /// each where its tab stands.
    fn find_missing(
        &mut self,
        tried: &Entity<MissingSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = tried.read(cx).folder().to_owned();
        if !folder.is_dir() {
            window.push_notification(Notification::warning(not_available(&folder)), cx);
            return;
        }
        let tabs = self.missing.iter().map(|tab| tab.panel.clone());
        let mut waiting: Vec<_> = tabs
            .filter(|panel| panel.read(cx).folder() == folder)
            .collect();
        // The one asked for is opened last, which leaves it in front.
        waiting.sort_by_key(|panel| panel == tried);
        for panel in waiting {
            let saved = panel.read(cx).saved().clone();
            let place = self.tab_place(PanelId::from(panel.entity_id()));
            if self.receive_session(&saved, place, window, cx) {
                self.close_missing(panel, window, cx);
            }
        }
    }

    fn close_missing(
        &mut self,
        panel: Entity<MissingSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dock
            .update(cx, |dock, cx| dock.remove_panel(panel, window, cx));
    }

    fn forget_missing(
        &mut self,
        panel: &Entity<MissingSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.missing.retain(|tab| tab.panel != *panel);
        if self.active_chat.is_none() && self.missing.is_empty() {
            self.show_start_page(window, cx);
        }
        self.save_layout(cx);
        cx.notify();
    }
}
