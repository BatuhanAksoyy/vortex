//! Deleting stored conversations, once the user said yes.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Window,
    component::{WindowExt as _, notification::Notification},
};
use vortex_agent::Deletion;
use vortex_chat::alert;

use super::{ConversationPicker, menu::Held};

impl ConversationPicker {
    /// What would delete a conversation; `None` when its harness does not.
    pub(super) fn deletion(&self, held: &Held) -> Option<Deletion> {
        let mut backends = self.backends.as_ref()?.iter();
        let backend = backends.find(|backend| backend.name() == held.session.agent)?;
        let folder = held.folder.as_deref().unwrap_or(&self.project);
        backend.delete_session(folder, &held.session.id)
    }

    /// Why a conversation cannot be deleted now, if so: who works in it
    /// would go on writing what is gone.
    pub(super) fn kept_from_deleting(&self, held: &Held, cx: &App) -> Option<String> {
        let session = &held.session;
        let here = self.current.as_deref() == Some(session.id.as_str());
        let why = if here || crate::windows::is_shown(&session.id, cx) {
            "It is open in a tab. Close the tab, then delete it."
        } else if session.open_elsewhere {
            "It is open in another program. Close it there, then delete it."
        } else if self.deletion(held).is_none() {
            let harness = vortex_chat::agent_title(session.agent);
            return Some(format!("{harness} does not delete conversations."));
        } else {
            return None;
        };
        Some(why.to_owned())
    }

    pub(super) fn ask_delete(
        &self,
        mut chosen: Vec<Held>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let [held] = &chosen[..]
            && let Some(why) = self.kept_from_deleting(held, cx)
        {
            window.push_notification(Notification::info(why), cx);
            return;
        }
        chosen.retain(|held| self.kept_from_deleting(held, cx).is_none());
        let deletions = chosen.iter().filter_map(|held| self.deletion(held));
        let restored = deletions.filter(|it| matches!(it, Deletion::Files(_)));
        let Some((title, what, verb)) = words(&chosen, restored.count()) else {
            return;
        };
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
                match delete(deletion).await {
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

async fn delete(deletion: Deletion) -> anyhow::Result<()> {
    match deletion {
        Deletion::Files(files) => files
            .iter()
            .try_for_each(|file| vortex_project::trash(file)),
        Deletion::ForGood(deleted) => deleted.await,
    }
}

/// The question, what it means, and the button that says yes, where
/// `restored` of the `chosen` can be had back.
fn words(chosen: &[Held], restored: usize) -> Option<(String, String, &'static str)> {
    let count = chosen.len();
    let title = match chosen {
        [] => return None,
        [one] => format!("Delete “{}”?", one.session.title),
        _ => format!("Delete {count} conversations?"),
    };
    let lost = count - restored;
    let (mut what, verb) = match (restored, lost) {
        (1, 0) => (
            "It moves to the trash, where you can restore it from.".to_owned(),
            "Move to Trash",
        ),
        (_, 0) => (
            "They move to the trash, where you can restore them from.".to_owned(),
            "Move to Trash",
        ),
        (0, _) => (
            "This is for good and cannot be undone.".to_owned(),
            "Delete",
        ),
        _ => (
            format!("Can be restored from the trash: {restored}. Gone for good: {lost}."),
            "Delete",
        ),
    };
    if chosen.iter().any(|held| held.folder.is_some()) {
        what.push_str(" Worktrees and the changes in them stay.");
    }
    Some((title, what, verb))
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use vortex_agent::PastSession;

    use super::*;

    fn held(title: &str, folder: Option<&str>) -> Held {
        Held {
            session: PastSession {
                id: title.to_owned(),
                title: title.to_owned(),
                updated_at: SystemTime::UNIX_EPOCH,
                open_elsewhere: false,
                agent: "claude",
            },
            folder: folder.map(Into::into),
        }
    }

    #[test]
    fn the_question_says_what_can_be_had_back() {
        assert_eq!(words(&[], 0), None);
        let (title, what, verb) = words(&[held("swarm", None)], 1).unwrap();
        assert_eq!((&*title, verb), ("Delete “swarm”?", "Move to Trash"));
        assert_eq!(
            what,
            "It moves to the trash, where you can restore it from."
        );
        let several = [held("a", None), held("b", Some("/tree")), held("c", None)];
        let (title, what, verb) = words(&several, 2).unwrap();
        assert_eq!((&*title, verb), ("Delete 3 conversations?", "Delete"));
        assert_eq!(
            what,
            "Can be restored from the trash: 2. Gone for good: 1. Worktrees and the changes in \
             them stay."
        );
    }
}
