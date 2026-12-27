//! Closing a tab and deleting its conversation in one step, for a session
//! that was only a try.

use std::time::Duration;

use gpui_kit::{
    App, AppContext as _, AsyncApp, Context, Entity, Window,
    component::{WindowExt as _, notification::Notification},
};
use vortex_agent::Deletion;
use vortex_chat::alert;

use super::{super::Workspace, Asked, names_at_work};
use crate::{chat_panel::ChatPanel, deleting};

/// How often it is looked whether the agent's process has ended, and how
/// many times at most.
const LOOK: Duration = Duration::from_millis(100);
const LOOKS: usize = 50;

impl Workspace {
    pub(in crate::workspace) fn ask_to_close_and_delete(
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = panel.read(cx);
        let Some(deletion) = this.deletion(cx) else {
            return;
        };
        let name = crate::chat_panel::tab_title(this.chat().read(cx).title());
        let title = format!("Close and delete “{name}”?");
        let asked = Asked {
            title: "",
            verb: "",
            agents: names_at_work(std::iter::once(this), cx),
            programs: this.programs(cx),
            unsaved: Vec::new(),
        };
        let restored = usize::from(matches!(deletion, Deletion::Files(_)));
        let in_worktree = vortex_git::main_checkout_of(this.project().read(cx).root()).is_some();
        let (mut what, verb) = deleting::meaning(restored, 1 - restored, in_worktree);
        if !asked.loses_nothing() {
            what = format!("{what} {}", asked.description(cx));
        }
        let (workspace, closed) = (cx.entity().downgrade(), panel.clone());
        let act = move |window: &mut Window, cx: &mut App| {
            let _ = workspace.update(cx, |this, cx| this.close_and_delete(&closed, window, cx));
        };
        alert::confirm(title, what, (verb, act), window, cx);
    }

    fn close_and_delete(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = panel.read(cx);
        let chat = this.chat().read(cx);
        let (Some(id), Some(deletion)) = (chat.session_id(), this.deletion(cx)) else {
            return;
        };
        let (id, process) = (id.to_owned(), chat.process_id());
        let sessions = this.project().read(cx).sessions().clone();
        self.close_chat(panel, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            // An agent that still runs would write what is gone anew.
            if let Some(process) = process {
                ended(process, cx).await;
            }
            let deleted = cx.background_spawn(deleting::delete(deletion)).await;
            let _ = this.update_in(cx, |this, window, cx| match deleted {
                Ok(()) => {
                    this.forget_closed(&id);
                    sessions.update(cx, |sessions, cx| sessions.remove(&[id], cx));
                }
                Err(error) => {
                    let note = Notification::error(format!("Not deleted: {error:#}"));
                    window.push_notification(note, cx);
                }
            });
        })
        .detach();
    }
}

/// Waits until `process` ended, though not for ever.
async fn ended(process: u32, cx: &AsyncApp) {
    for _ in 0..LOOKS {
        let alive = async move { vortex_sys::alive(process) };
        if !cx.background_spawn(alive).await {
            return;
        }
        cx.background_executor().timer(LOOK).await;
    }
}
