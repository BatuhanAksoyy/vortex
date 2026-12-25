//! What a right click on a conversation offers.

use std::path::PathBuf;

use gpui_kit::{
    Context, Entity, WeakEntity, Window,
    component::menu::{PopupMenu, PopupMenuItem},
};
use vortex_agent::PastSession;

use super::ConversationPicker;
use crate::session_list::{SessionList, ask_name};

/// A conversation and the worktree it is held in, when not in the project's
/// folder.
#[derive(Clone)]
pub(super) struct Held {
    pub session: PastSession,
    pub folder: Option<PathBuf>,
}

pub(super) fn of(
    page: WeakEntity<ConversationPicker>,
    held: Held,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, cx| {
        let Some(this) = page.upgrade() else {
            return menu;
        };
        let this = this.read(cx);
        let menu = menu
            .item(open(page.clone(), held.clone()))
            .item(rename(this.sessions.clone(), held.session.clone()));
        if this.deletion(&held).is_none() {
            return menu;
        }
        menu.item(select(page.clone(), held.clone()))
            .separator()
            .item(delete(page.clone(), held.clone()))
    }
}

fn open(page: WeakEntity<ConversationPicker>, held: Held) -> PopupMenuItem {
    PopupMenuItem::new("Open").on_click(move |_, _, cx| {
        let _ = page.update(cx, |page, cx| page.pick(&held, cx));
    })
}

fn rename(sessions: Entity<SessionList>, session: PastSession) -> PopupMenuItem {
    PopupMenuItem::new("Rename…").on_click(move |_, window, cx| {
        let (id, current) = (session.id.clone(), session.title.clone());
        ask_name(id, current, &sessions, window, cx);
    })
}

/// Chooses it, and the rows clicked next with it.
fn select(page: WeakEntity<ConversationPicker>, held: Held) -> PopupMenuItem {
    PopupMenuItem::new("Select").on_click(move |_, window, cx| {
        let _ = page.update(cx, |page, cx| page.choose(&held, window, cx));
    })
}

fn delete(page: WeakEntity<ConversationPicker>, held: Held) -> PopupMenuItem {
    PopupMenuItem::new("Delete…").on_click(move |_, window, cx| {
        let _ = page.update(cx, |page, cx| {
            page.ask_delete(vec![held.clone()], window, cx);
        });
    })
}
