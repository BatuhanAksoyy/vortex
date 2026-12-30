//! Going on with a stored conversation picked on a chat's conversations
//! page.

use std::path::Path;

use gpui_kit::{Context, Window};
use vortex_agent::PastSession;
use vortex_chat::Status;

use super::{
    Workspace,
    chats::{Place, focus},
};

impl Workspace {
    /// Switches the active chat to the conversation `session`, or shows the
    /// tab that shows it already, in this window or another, so no two
    /// processes run one conversation. A
    /// chat in the middle of a turn keeps its conversation, and one held in a
    /// `worktree` has another folder: they open in a new tab beside it.
    pub(super) fn open_conversation(
        &mut self,
        session: &PastSession,
        worktree: Option<&Path>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.active_chat.clone() else {
            return;
        };
        if let Some(shown) = self.chat_showing(&session.id, cx) {
            self.show_chat_panel(&shown, window, cx);
            return;
        }
        let this = window.window_handle();
        if let Some(other) = crate::windows::showing_elsewhere(&session.id, this, cx) {
            crate::windows::show_conversation(other, session.id.clone(), cx);
            return;
        }
        if let Some(folder) = worktree {
            let (session, there) = (session.clone(), folder.to_path_buf());
            let open = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.open_conversation(&session, Some(&there), window, cx);
            };
            if self.back_in_worktree(folder, open, window, cx) {
                return;
            }
        }
        let project = match worktree {
            Some(folder) => self.project_at(folder, window, cx),
            None => panel.read(cx).project().clone(),
        };
        let mut chat = panel.read(cx).chat().clone();
        if worktree.is_some() || chat.read(cx).status() == Status::Running {
            chat = self.add_chat(Place::Tab, &project, window, cx);
        }
        chat.update(cx, |chat, cx| {
            let stored = vortex_chat::Stored {
                agent: session.agent,
                id: &session.id,
                open_elsewhere: session.open_elsewhere,
            };
            chat.open_session(&stored, window, cx);
        });
        self.sync_titles(&project, cx);
        focus(&chat, window, cx);
    }
}
