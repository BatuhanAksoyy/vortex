//! The menu a right click opens on a chat's tab.

use gpui_kit::{
    App, ClipboardItem, Entity, SharedString, WeakEntity, Window,
    component::menu::{PopupMenu, PopupMenuItem},
};
use vortex_chat::ChatView;

use super::{ChatPanel, ChatPanelEvent};
use crate::{
    menu_label::truncated,
    name_prompt::{self, Question},
    project::Project,
    workspace::Destination,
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
        .item(item("New Session", ChatPanelEvent::NewTab))
        .item(item(
            "New Session in a Worktree",
            ChatPanelEvent::NewWorktree,
        ))
        .item(item(
            "New Session in a Worktree From…",
            ChatPanelEvent::NewWorktreeFrom,
        ))
        .item(item("Split Right", ChatPanelEvent::SplitRight))
        .item(item("Split Down", ChatPanelEvent::SplitDown))
        .item(item(
            "Move to New Window",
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
        .item(item("Close Others", ChatPanelEvent::CloseOthers));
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
    menu.item(copy_id(id))
}

fn close_all(panel: &WeakEntity<ChatPanel>, cx: &App) -> Option<PopupMenuItem> {
    let name = panel.upgrade()?.read(cx).project().read(cx).name();
    let label = SharedString::from(format!("Close All in {name}"));
    let panel = panel.clone();
    let closes = PopupMenuItem::element(truncated(label));
    Some(closes.on_click(move |_, _, cx| {
        let _ = panel.update(cx, |_, cx| cx.emit(ChatPanelEvent::CloseProject));
    }))
}

/// Asks for a name for the conversation, which then shows in its tab and
/// wherever else it is listed, in place of what the harness calls it.
fn rename(id: String, project: Entity<Project>, chat: Entity<ChatView>) -> PopupMenuItem {
    PopupMenuItem::new("Rename…").on_click(move |_, window: &mut Window, cx| {
        let current = chat.read(cx).title().unwrap_or_default().to_owned();
        let question = Question {
            title: "Rename session".into(),
            action: "Rename",
            initial: current,
        };
        let (id, project) = (id.clone(), project.clone());
        let submit = move |name: &str, _: &mut Window, cx: &mut App| {
            anyhow::ensure!(!name.is_empty(), "Give the session a name.");
            let sessions = project.read(cx).sessions().clone();
            sessions.update(cx, |sessions, cx| sessions.rename(&id, name, cx))
        };
        name_prompt::ask(question, submit, window, cx);
    })
}

fn copy_id(id: String) -> PopupMenuItem {
    PopupMenuItem::new("Copy Session ID").on_click(move |_, _: &mut Window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
    })
}
