//! Deleting stored conversations, once the user said yes.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Window,
    component::{WindowExt as _, notification::Notification},
};
use vortex_agent::Deletion;
use vortex_chat::alert;

use super::{ConversationPicker, menu::Held};
use crate::deleting;

impl ConversationPicker {
    /// What would delete a conversation; `None` when its harness does not.
    pub(super) fn deletion(&self, held: &Held) -> Option<Deletion> {
        let tree = held.worktree.as_ref().map(|tree| tree.folder.as_path());
        let folder = tree.unwrap_or(&self.project);
        let session = &held.session;
        deleting::deletion(self.backends.as_ref()?, session.agent, folder, &session.id)
    }

    /// Why a conversation can be neither deleted nor put away now, if so:
    /// who works in it goes on writing it.
    pub(super) fn in_use(&self, held: &Held, cx: &App) -> Option<&'static str> {
        let session = &held.session;
        let here = self.current.as_deref() == Some(session.id.as_str());
        if here || crate::windows::is_shown(&session.id, cx) {
            Some("It is open in a tab. Close the tab first.")
        } else if session.open_elsewhere {
            Some("It is open in another program. Close it there first.")
        } else {
            None
        }
    }

    fn kept_from_deleting(&self, held: &Held, cx: &App) -> Option<String> {
        if let Some(why) = self.in_use(held, cx) {
            return Some(why.to_owned());
        }
        let harness = vortex_chat::agent_title(held.session.agent);
        let deletes = self.deletion(held).is_some();
        (!deletes).then(|| format!("{harness} does not delete conversations."))
    }

    pub(super) fn ask_delete(
        &self,
        mut chosen: Vec<Held>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kept = chosen.first();
        let why = kept.and_then(|held| self.kept_from_deleting(held, cx));
        chosen.retain(|held| self.kept_from_deleting(held, cx).is_none());
        if let (true, Some(why)) = (chosen.is_empty(), why) {
            window.push_notification(Notification::info(why), cx);
            return;
        }
        let deletions = chosen.iter().filter_map(|held| self.deletion(held));
        let restored = deletions.filter(|it| matches!(it, Deletion::Files(_)));
        let restored = restored.count();
        let title = match &chosen[..] {
            [] => return,
            [one] => format!("Delete “{}”?", one.session.title),
            _ => format!("Delete {} conversations?", chosen.len()),
        };
        let in_worktree = chosen.iter().any(|held| held.worktree.is_some());
        let (what, verb) = deleting::meaning(restored, chosen.len() - restored, in_worktree);
        let page = cx.entity();
        let delete = move |window: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| page.delete(&chosen, window, cx));
        };
        alert::confirm(title, what, (verb, delete), window, cx);
    }

    fn delete(&mut self, chosen: &[Held], window: &mut Window, cx: &mut Context<Self>) {
        self.choose_none(cx);
        let deletions: Vec<_> = chosen
            .iter()
            .filter_map(|held| Some((held.session.id.clone(), self.deletion(held)?)))
            .collect();
        let deleting = cx.background_spawn(async move {
            let (mut gone, mut refused) = (Vec::new(), None);
            for (id, deletion) in deletions {
                match deleting::delete(deletion).await {
                    Ok(()) => gone.push(id),
                    Err(error) => refused = Some(error),
                }
            }
            (gone, refused)
        });
        let sessions = self.sessions.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (gone, refused) = deleting.await;
            // The list outlives this page.
            sessions.update(cx, |sessions, cx| sessions.remove(&gone, cx));
            let _ = this.update(cx, |this, cx| this.forget(&gone, cx));
            if let Some(error) = refused {
                let note = Notification::error(format!("Not deleted: {error:#}"));
                let _ = cx.update(|window, cx| window.push_notification(note, cx));
            }
        })
        .detach();
    }

    fn forget(&mut self, gone: &[String], cx: &mut Context<Self>) {
        self.kept.retain(|kept| !gone.contains(&kept.session.id));
        cx.notify();
    }
}
