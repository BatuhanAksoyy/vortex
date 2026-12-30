//! Keeping the chat layout across restarts: which conversations are open,
//! in which groups, split how.

use std::path::PathBuf;

use gpui_kit::{
    App, Axis, Context, Entity, Window,
    component::dock::{DockLayout, DockPlacement, PaneNode, PaneRef, PanelId, panel_handle},
    px,
};

use vortex_chat::{ChatView, SignIn};

use super::Workspace;
use crate::{
    chat_panel::ChatPanel,
    project::Project,
    remote,
    saved_layout::{Pane, SavedChat, Slot},
};

/// A part of the kept layout, and the chat its first group shows; `None`
/// when that group's folder is not there.
type Built = (DockLayout, Option<Entity<ChatPanel>>);

/// What a kept tab opens as.
enum Kept {
    /// In its project; whether another program has the conversation open.
    There(Entity<Project>, bool),
    /// Its folder, which is not there.
    Missing(PathBuf),
}

impl Workspace {
    /// The conversation the chat in dock panel `id` shows, and its account.
    pub(super) fn saved_chat_in(&self, id: PanelId, cx: &gpui_kit::App) -> Option<SavedChat> {
        let Some(panel) = self.chat_in(id) else {
            return self.missing_chat_in(id, cx);
        };
        let panel = panel.read(cx);
        let chat = panel.chat().read(cx);
        let own = panel.session_settings();
        Some(SavedChat {
            folder: Some(chat.cwd().to_owned()),
            // Codex's conversation with nothing said yet is not worth reopening.
            session: chat
                .session_id()
                .filter(|_| !chat.is_blank())
                .map(str::to_owned),
            agent: Some(chat.agent_name().to_owned()),
            account: chat.account().map(str::to_owned),
            mode: chat.known_mode(),
            after_plan: chat.mode_after_plan(),
            effort: chat.known_effort(),
            draft: chat.blank_draft().map(str::to_owned),
            settings: own
                .as_object()
                .is_some_and(|it| !it.is_empty())
                .then(|| own.clone()),
            terminals: self.terminals_to_keep(self.chat_in(id)?.entity_id(), cx),
            browser: self.browser_to_keep(self.chat_in(id)?.entity_id(), cx),
        })
    }

    /// Opens the layout kept for the window once its conversations are
    /// listed, then the folder Vortex was started in.
    pub(super) fn start_chats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.serve_agent_tools(window, cx);
        if let Some(dir) = self.data_dir.clone() {
            remote::hub(cx).update(cx, |hub, cx| hub.use_data_dir(dir, cx));
        }
        let folder = self.first.folder.clone();
        let kept = self.layouts.as_ref();
        let pane = kept.and_then(|file| file.load(folder.as_deref()));
        let Some(pane) = pane else {
            self.start_in_folder(window, cx);
            return;
        };
        // Kept until the listings say which conversations still exist and
        // which are open in another process, so none is resumed blindly.
        for folder in pane.folders() {
            self.project_at(&folder, window, cx);
        }
        self.pending_layout = Some(pane);
        self.restore_layout(window, cx);
    }

    /// Opens the kept layout, once every project's conversations are listed.
    pub(super) fn restore_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let projects = self.projects.iter().map(|(project, _)| project.read(cx));
        if !projects.into_iter().all(|p| p.sessions().read(cx).loaded()) {
            return;
        }
        let Some(pane) = self.pending_layout.take() else {
            return;
        };
        if let Some((layout, shown)) = self.build(&pane, window, cx) {
            // The center's root must be a split.
            let layout = match pane {
                Pane::Split { .. } => layout,
                Pane::Tabs { .. } => DockLayout::h_split().child(layout, None),
            };
            self.dock
                .update(cx, |dock, cx| dock.set_center(layout, window, cx));
            self.activate(shown, window, cx);
            self.sync_running(cx);
        }
        self.start_in_folder(window, cx);
    }

    /// The dock layout for `pane` with a chat resuming each conversation
    /// still listed, and the chat its first group displays.
    fn build(&mut self, pane: &Pane, window: &mut Window, cx: &mut Context<Self>) -> Option<Built> {
        let (vertical, children) = match pane {
            Pane::Split { vertical, children } => (*vertical, children),
            Pane::Tabs { active, chats } => {
                return self.build_tabs(*active, chats, window, cx);
            }
        };
        let built: Vec<_> = children
            .iter()
            .filter_map(|slot| {
                let (layout, shown) = self.build(&slot.pane, window, cx)?;
                Some((layout, slot.size, shown))
            })
            .collect();
        if built.is_empty() {
            return None;
        }
        let shown = built.iter().find_map(|(_, _, shown)| shown.clone());
        let split = if vertical {
            DockLayout::v_split()
        } else {
            DockLayout::h_split()
        };
        let split = built.into_iter().fold(split, |split, (layout, size, _)| {
            split.child(layout, size.map(px))
        });
        Some((split, shown))
    }

    fn build_tabs(
        &mut self,
        active: usize,
        chats: &[SavedChat],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Built> {
        let chats = chats.iter().enumerate();
        let found: Vec<_> = chats
            .filter_map(|(ix, saved)| Some((ix, saved, self.kept_tab(saved, window, cx)?)))
            .collect();
        if found.is_empty() {
            return None;
        }
        let active = found.iter().position(|(ix, ..)| *ix == active);
        let active = active.unwrap_or_default();
        let mut tabs = DockLayout::tabs();
        let mut shown = None;
        for (ix, (_, saved, kept)) in found.into_iter().enumerate() {
            let (project, open_elsewhere) = match kept {
                Kept::Missing(folder) => {
                    let panel = self.missing_panel(saved, &folder, window, cx);
                    tabs = tabs.panel_view(panel_handle(panel), cx);
                    continue;
                }
                Kept::There(project, open_elsewhere) => (project, open_elsewhere),
            };
            let panel = self.reopened_panel(saved, &project, window, cx);
            let chat = panel.read(cx).chat().clone();
            if ix == active {
                shown = Some(panel.clone());
            } else {
                chat.update(cx, |chat, _| chat.start_when_shown());
            }
            chat.update(cx, |chat, cx| {
                resume(chat, saved, open_elsewhere, window, cx);
            });
            tabs = tabs.panel_view(panel_handle(panel), cx);
        }
        Some((tabs.active_index(active), shown))
    }

    /// What is left of a tab: nothing when its conversation is known to be
    /// deleted or another window shows it.
    fn kept_tab(
        &mut self,
        saved: &SavedChat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Kept> {
        let this = window.window_handle();
        let session = saved.session.as_deref();
        let shown_already = session.and_then(|id| crate::windows::showing_elsewhere(id, this, cx));
        if shown_already.is_some() {
            return None;
        }
        let folder = saved.folder.as_deref()?;
        if !folder.is_dir() {
            return Some(Kept::Missing(folder.to_owned()));
        }
        let project = self.project_at(folder, window, cx);
        // A blank tab comes back blank.
        let Some(id) = session else {
            return Some(Kept::There(project, false));
        };
        let listed = project.read(cx).sessions().read(cx);
        // Layouts kept before there were other agents name none.
        let agent = saved.agent.as_deref().unwrap_or("claude");
        // Its CLI may be back at the next start, so the tab stays and says
        // what is wrong.
        let unknown = (!listed.knows(agent)).then_some(false);
        let open_elsewhere = listed.open_elsewhere(id).or(unknown)?;
        Some(Kept::There(project, open_elsewhere))
    }

    /// A panel for `saved`, with its own settings, whose conversation is
    /// yet to be opened.
    pub(super) fn reopened_panel(
        &mut self,
        saved: &SavedChat,
        project: &Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ChatPanel> {
        let agent = saved.agent.clone().unwrap_or_default();
        let panel = self.new_chat_panel(project, &agent, window, cx);
        if let Some(own) = saved.settings.clone() {
            panel.update(cx, |panel, cx| panel.restore_session_settings(own, cx));
        }
        if let Some(kept) = saved.terminals.clone() {
            let tabs = self.chat_terminals(&panel, window, cx);
            tabs.update(cx, |tabs, cx| tabs.restore(kept, window, cx));
        }
        if let Some(kept) = saved.browser.clone() {
            let tabs = self.chat_browser(&panel, window, cx);
            tabs.update(cx, |tabs, cx| tabs.restore(kept, window, cx));
        }
        panel
    }

    /// Writes the layout down for the next start.
    pub(super) fn save_layout(&self, cx: &App) {
        // Until restored, the dock does not show the kept layout yet.
        if self.pending_layout.is_some() {
            return;
        }
        let Some(file) = &self.layouts else {
            return;
        };
        let pane = self
            .dock
            .read(cx)
            .layout(DockPlacement::Center)
            .map(|tree| self.saved_pane(tree.root(), cx))
            .and_then(Pane::pruned);
        if let Err(error) = file.save(pane) {
            log::warn!("cannot keep the session layout: {error:#}");
        }
    }

    fn saved_pane(&self, node: &PaneNode, cx: &App) -> Pane {
        match node.kind() {
            PaneRef::Split {
                axis,
                children,
                sizes,
            } => Pane::Split {
                vertical: axis == Axis::Vertical,
                children: children
                    .iter()
                    .zip(sizes)
                    .map(|(child, size)| Slot {
                        pane: self.saved_pane(child, cx),
                        size: size.map(f32::from),
                    })
                    .collect(),
            },
            PaneRef::Tabs { panels, active_ix } => {
                let kept = panels.iter().enumerate();
                let (places, chats): (Vec<usize>, Vec<SavedChat>) = kept
                    .filter_map(|(ix, id)| Some((ix, self.saved_chat_in(*id, cx)?)))
                    .unzip();
                // By its place: new sessions all look the same.
                let active = places.iter().position(|ix| *ix == active_ix);
                Pane::Tabs {
                    active: active.unwrap_or_default(),
                    chats,
                }
            }
        }
    }
}

/// Opens `saved` in `chat`, with its account, mode and effort from the first
/// process on.
pub(super) fn resume(
    chat: &mut ChatView,
    saved: &SavedChat,
    open_elsewhere: bool,
    window: &mut Window,
    cx: &mut Context<ChatView>,
) {
    let sign_in = saved.account.clone().map_or(SignIn::Usual, SignIn::Added);
    chat.start_signed_in(&sign_in, cx);
    for mode in [saved.after_plan, saved.mode].into_iter().flatten() {
        chat.start_in_mode(mode, cx);
    }
    if let Some(effort) = saved.effort {
        chat.start_with_effort(effort, cx);
    }
    if let Some(id) = &saved.session {
        let agent = saved.agent.clone().unwrap_or_default();
        let stored = vortex_chat::Stored {
            agent: &agent,
            id,
            open_elsewhere,
        };
        chat.open_session(&stored, window, cx);
    } else if let Some(draft) = &saved.draft {
        chat.restore_draft(draft, window, cx);
    }
}
