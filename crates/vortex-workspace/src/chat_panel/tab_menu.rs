//! The menu a right click opens on a chat's tab.

use gpui_kit::{
    App, ClipboardItem, Entity, WeakEntity, Window,
    component::menu::{PopupMenu, PopupMenuItem},
};
use vortex_chat::ChatView;

use super::{ChatPanel, ChatPanelEvent};

/// The tab's menu: what its buttons and close do, and the conversation's id
/// once there is one.
pub(super) fn build(
    menu: PopupMenu,
    panel: &WeakEntity<ChatPanel>,
    chat: &Entity<ChatView>,
    cx: &App,
) -> PopupMenu {
    let item = |label: &'static str, event: ChatPanelEvent| {
        let panel = panel.clone();
        PopupMenuItem::new(label).on_click(move |_, _, cx| {
            let _ = panel.update(cx, |_, cx| cx.emit(event.clone()));
        })
    };
    let menu = menu
        .item(item("New Session", ChatPanelEvent::NewTab))
        .item(item(
            "New Session in a Worktree",
            ChatPanelEvent::NewWorktree,
        ))
        .item(item("Split Right", ChatPanelEvent::SplitRight))
        .separator()
        .item(item("Close", ChatPanelEvent::Close));
    match chat.read(cx).session_id().map(str::to_owned) {
        Some(id) => menu.separator().item(copy_id(id)),
        None => menu,
    }
}

fn copy_id(id: String) -> PopupMenuItem {
    PopupMenuItem::new("Copy Session ID").on_click(move |_, _: &mut Window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
    })
}
