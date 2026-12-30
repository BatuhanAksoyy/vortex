//! Sessions closed in this window, to open again, and sessions that move
//! from one window to another: each closes here and goes on there from what
//! its tab keeps.

use std::collections::HashMap;

use gpui_kit::{
    AnyWindowHandle, Context, Entity, WeakEntity, Window,
    component::{
        WindowExt as _,
        dock::{DockPlacement, InsertTarget, NodeId, PaneRef, PanelId, panel_handle},
        notification::Notification,
    },
};

use super::Workspace;
use crate::{chat_panel::ChatPanel, saved_layout::SavedChat, windows};

/// Sessions closed before the last this many are found in the conversations
/// list only.
const MAX_CLOSED: usize = 20;

struct ClosedSession {
    saved: SavedChat,
    place: Option<(NodeId, usize)>,
}

/// What the window knows of its tabs beside what the dock does.
#[derive(Default)]
pub(super) struct Tabs {
    /// Where each last stood, which the dock no longer tells of one closed.
    places: HashMap<PanelId, (NodeId, usize)>,
    /// The latest last.
    closed: Vec<ClosedSession>,
    /// The session that moves once its turn is done.
    moving: Option<(WeakEntity<ChatPanel>, Destination)>,
}

/// The window a session is moved to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    New,
    Window(AnyWindowHandle),
}

impl Workspace {
    /// Follows where the tabs stand.
    pub(super) fn note_tab_places(&mut self, cx: &Context<Self>) {
        let dock = self.dock.read(cx);
        let Some(tree) = dock.layout(DockPlacement::Center) else {
            return;
        };
        let places = &mut self.tabs.places;
        tree.root().walk(&mut |node| {
            if let PaneRef::Tabs { panels, .. } = node.kind() {
                let stand = panels.iter().enumerate();
                places.extend(stand.map(|(ix, panel)| (*panel, (node.id(), ix))));
            }
        });
    }

    /// The group a tab stands in, and its place there.
    pub(super) fn tab_place(&self, panel: PanelId) -> Option<(NodeId, usize)> {
        self.tabs.places.get(&panel).copied()
    }

    /// Keeps the session of `panel`, whose tab was closed, to reopen; one
    /// with nothing in it is not worth it.
    pub(super) fn remember_closed(&mut self, panel: &Entity<ChatPanel>, cx: &Context<Self>) {
        let id = PanelId::from(panel.entity_id());
        let place = self.tabs.places.remove(&id);
        let saved = self.saved_chat_in(id, cx);
        let Some(saved) = saved.filter(|it| it.session.is_some() || it.draft.is_some()) else {
            return;
        };
        if panel.read(cx).is_moving() {
            return;
        }
        self.tabs.closed.push(ClosedSession { saved, place });
        if self.tabs.closed.len() > MAX_CLOSED {
            self.tabs.closed.remove(0);
        }
    }

    /// Reopens the conversation `id` no more: it was deleted.
    pub(super) fn forget_closed(&mut self, id: &str) {
        let closed = &mut self.tabs.closed;
        closed.retain(|it| it.saved.session.as_deref() != Some(id));
    }

    /// Opens the session closed last again, where its tab was.
    pub fn reopen_closed_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(ClosedSession { saved, place }) = self.tabs.closed.pop() {
            let folder = saved.folder.clone().unwrap_or_default();
            let (again, there) = (saved.clone(), place);
            let open = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.receive_session(&again, there, window, cx);
            };
            if self.back_in_worktree(&folder, open, window, cx)
                || self.receive_session(&saved, place, window, cx)
            {
                return;
            }
        }
        window.push_notification(Notification::info("No closed session to reopen."), cx);
    }

    /// Opens `saved` in a tab, at `place` while that group is there; `false`
    /// when its folder is gone or it is open already, which shows it.
    pub(crate) fn receive_session(
        &mut self,
        saved: &SavedChat,
        place: Option<(NodeId, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let shown = saved.session.as_deref();
        if let Some(open) = shown.and_then(|id| self.chat_showing(id, cx)) {
            self.show_chat_panel(&open, window, cx);
            return true;
        }
        let Some(folder) = saved.folder.as_deref().filter(|folder| folder.is_dir()) else {
            return false;
        };
        let project = self.project_at(folder, window, cx);
        let panel = self.reopened_panel(saved, &project, window, cx);
        let chat = panel.read(cx).chat().clone();
        // Closed here a moment ago, so no other program holds it by now.
        chat.update(cx, |chat, cx| {
            super::layout::resume(chat, saved, false, window, cx);
        });
        let place = place.filter(|(node, _)| {
            let dock = self.dock.read(cx);
            let tree = dock.layout(DockPlacement::Center);
            tree.is_some_and(|tree| tree.find_node(*node).is_some())
        });
        let target = place
            .map(|(node, ix)| (node, Some(ix)))
            .or_else(|| Some((self.focused_group(cx)?, None)));
        self.dock_tab(&panel, target, window, cx);
        self.activate(Some(panel), window, cx);
        self.sync_running(cx);
        super::chats::focus(&chat, window, cx);
        self.save_layout(cx);
        true
    }

    /// Adds `panel` as a tab of `target`'s group, at its place there or last.
    pub(super) fn dock_tab(
        &mut self,
        panel: &Entity<ChatPanel>,
        target: Option<(NodeId, Option<usize>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = PanelId::from(panel.entity_id());
        let handle = panel_handle(panel.clone());
        self.dock.update(cx, |dock, cx| {
            dock.add_panel_view(handle, DockPlacement::Center, None, window, cx);
            if let Some((node, ix)) = target {
                let target = InsertTarget::Tabs {
                    node,
                    ix,
                    activate: true,
                };
                dock.move_panel(id, target, window, cx);
            }
        });
    }

    /// Moves the session of `panel` to another window once its turn is done.
    pub(super) fn move_session(
        &mut self,
        panel: &Entity<ChatPanel>,
        to: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if panel.read(cx).is_working(cx) {
            // Its process answers to this window, so the turn ends here.
            self.tabs.moving = Some((panel.downgrade(), to));
            let text = "The session moves once its turn is done.";
            window.push_notification(Notification::info(text), cx);
            return;
        }
        let Some(saved) = self.saved_chat_in(PanelId::from(panel.entity_id()), cx) else {
            return;
        };
        panel.update(cx, |panel, _| panel.set_moving());
        self.close_chat(panel, window, cx);
        // Once the chat is gone, whose draft is kept as it goes.
        cx.defer(move |cx| match to {
            Destination::New => windows::open_with_session(saved, cx),
            Destination::Window(there) => {
                windows::give_session(there, &saved, cx);
            }
        });
    }

    /// The turn of `panel` ended: moves it if it waits to.
    pub(super) fn move_if_waiting(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let waiting = self.tabs.moving.as_ref();
        let to = waiting
            .filter(|(waits, _)| *waits == panel.downgrade())
            .map(|(_, to)| *to);
        if let Some(to) = to {
            self.tabs.moving = None;
            self.ask_to_move(panel, to, window, cx);
        }
    }
}
