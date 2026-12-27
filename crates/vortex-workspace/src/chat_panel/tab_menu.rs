//! The menu a right click opens on a chat's tab.

use gpui_kit::{
    App, ClipboardItem, Entity, SharedString, WeakEntity, Window,
    component::menu::{PopupMenu, PopupMenuItem},
};
use vortex_chat::ChatView;

use super::{ChatPanel, ChatPanelEvent};
use crate::{
    menu_label::truncated, project::Project, session_list::ask_name, workspace::Destination,
};

/// The tab's menu: what its buttons and close do, and the conversation's id
/// once there is one.
pub(super) fn build(
    menu: PopupMenu,
    panel: &WeakEntity<ChatPanel>,
    chat: &Entity<ChatView>,
    window: &Window,
    cx: &App,
) -> PopupMenu {
    let item = |label: &'static str, event: ChatPanelEvent| {
        let panel = panel.clone();
        PopupMenuItem::new(label).on_click(move |_, _, cx| {
            let _ = panel.update(cx, |_, cx| cx.emit(event.clone()));
        })
    };
    let menu = menu
        .item(item("New session", ChatPanelEvent::NewTab))
        .item(item(
            "New session in a worktree",
            ChatPanelEvent::NewWorktree,
        ))
        .item(item(
            "New session in a worktree from…",
            ChatPanelEvent::NewWorktreeFrom,
        ))
        .item(item("Split right", ChatPanelEvent::SplitRight))
        .item(item("Split down", ChatPanelEvent::SplitDown))
        .item(item(
            "Move to new window",
            ChatPanelEvent::MoveTo(Destination::New),
        ));
    let others = crate::windows::others(window.window_handle(), cx);
    let menu = others.into_iter().fold(menu, |menu, (there, name)| {
        let panel = panel.clone();
        let label = SharedString::from(format!("Move to {name}"));
        let to = ChatPanelEvent::MoveTo(Destination::Window(there));
        let moves = PopupMenuItem::element(truncated(label));
        menu.item(moves.on_click(move |_, _, cx| {
            let _ = panel.update(cx, |_, cx| cx.emit(to.clone()));
        }))
    });
    let menu = menu
        .separator()
        .item(item("Close", ChatPanelEvent::Close))
        .item(item("Close others", ChatPanelEvent::CloseOthers));
    let menu = match close_all(panel, cx) {
        Some(closes) => menu.item(closes),
        None => menu,
    };
    let Some(id) = chat.read(cx).session_id().map(str::to_owned) else {
        return menu;
    };
    let project = panel
        .upgrade()
        .map(|panel| panel.read(cx).project().clone());
    let menu = menu.separator();
    let menu = match project {
        Some(project) => menu.item(rename(id.clone(), project, chat.clone())),
        None => menu,
    };
    let menu = menu.item(copy_id(id));
    if panel
        .upgrade()
        .is_some_and(|panel| panel.read(cx).deletion(cx).is_some())
    {
        menu.item(item("Close and delete…", ChatPanelEvent::CloseAndDelete))
    } else {
        menu
    }
}

fn close_all(panel: &WeakEntity<ChatPanel>, cx: &App) -> Option<PopupMenuItem> {
    let name = panel.upgrade()?.read(cx).project().read(cx).name();
    let label = SharedString::from(format!("Close all in {name}"));
    let panel = panel.clone();
    let closes = PopupMenuItem::element(truncated(label));
    Some(closes.on_click(move |_, _, cx| {
        let _ = panel.update(cx, |_, cx| cx.emit(ChatPanelEvent::CloseProject));
    }))
}

fn rename(id: String, project: Entity<Project>, chat: Entity<ChatView>) -> PopupMenuItem {
    PopupMenuItem::new("Rename…").on_click(move |_, window: &mut Window, cx| {
        let current = chat.read(cx).title().unwrap_or_default().to_owned();
        let sessions = project.read(cx).sessions().clone();
        ask_name(id.clone(), current, &sessions, window, cx);
    })
}

fn copy_id(id: String) -> PopupMenuItem {
    PopupMenuItem::new("Copy session ID").on_click(move |_, _: &mut Window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
    })
}
