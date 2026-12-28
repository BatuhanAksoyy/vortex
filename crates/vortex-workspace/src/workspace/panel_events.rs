//! What the tabs ask of their window.

use gpui_kit::{Context, Entity, Window};

use super::{
    Workspace,
    chats::{Place, focus},
};
use crate::{
    chat_panel::{ChatPanel, ChatPanelEvent},
    side_panel::Page,
};

impl Workspace {
    pub(super) fn on_chat_panel(
        &mut self,
        panel: &Entity<ChatPanel>,
        event: &ChatPanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.keep_from_chat_panel(panel, event, window, cx)
            || self.on_leaving(panel, event, window, cx)
        {
            return;
        }
        self.go_to_chat(panel, window, cx);
        if let Some(place) = place_of(event) {
            let chat = self.add_beside(panel, place, window, cx);
            focus(&chat, window, cx);
            return;
        }
        match event {
            ChatPanelEvent::Open { session, worktree } => {
                self.open_conversation(session, worktree.as_deref(), window, cx);
            }
            ChatPanelEvent::OpenProject(folder) => self.open_folder(folder, window, cx),
            ChatPanelEvent::PickProject => self.pick_project(window, cx),
            ChatPanelEvent::BrowseProjects => self.prompt_open_folder(window, cx),
            ChatPanelEvent::NewWorktree => self.new_worktree_chat(panel, window, cx),
            ChatPanelEvent::NewWorktreeFrom => Self::ask_worktree(panel, window, cx),
            _ => {}
        }
    }

    /// The tabs that are to close, or to go on in another window; `false`
    /// for what the user stays in this one for. They may be behind others,
    /// and stay there while the user is asked.
    fn on_leaving(
        &mut self,
        panel: &Entity<ChatPanel>,
        event: &ChatPanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match event {
            ChatPanelEvent::Close => self.ask_to_close_chat(panel, window, cx),
            ChatPanelEvent::CloseAndDelete => Self::ask_to_close_and_delete(panel, window, cx),
            ChatPanelEvent::CloseOthers => self.ask_to_close_others(panel, window, cx),
            ChatPanelEvent::CloseProject => self.ask_to_close_project(panel, window, cx),
            ChatPanelEvent::MoveTo(to) => self.ask_to_move(panel, *to, window, cx),
            _ => return false,
        }
        true
    }

    /// Takes in what a chat panel reports without being worked in; `false`
    /// for what makes it the active chat.
    fn keep_from_chat_panel(
        &mut self,
        panel: &Entity<ChatPanel>,
        event: &ChatPanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match event {
            ChatPanelEvent::Resized => self.sync_tabs(cx),
            ChatPanelEvent::Removed => self.remove_chat(panel, window, cx),
            ChatPanelEvent::WorktreeGone => self.close_chat(panel, window, cx),
            ChatPanelEvent::SettingsChanged => self.save_layout(cx),
            ChatPanelEvent::ReviewTurn => self.show_page(Page::Git, window, cx),
            ChatPanelEvent::ForgetProject(folder) => self.forget_folder(folder),
            ChatPanelEvent::TerminalResized(height) => self.keep_terminal_height(*height, cx),
            ChatPanelEvent::SiteAnswer(allow) => self.answer_site(panel, *allow, window, cx),
            _ => return false,
        }
        true
    }
}

/// Where the new chat goes that `event` asks for, if it asks for one.
fn place_of(event: &ChatPanelEvent) -> Option<Place> {
    match event {
        ChatPanelEvent::NewTab => Some(Place::Tab),
        ChatPanelEvent::SplitRight => Some(Place::Right),
        ChatPanelEvent::SplitDown => Some(Place::Below),
        _ => None,
    }
}
