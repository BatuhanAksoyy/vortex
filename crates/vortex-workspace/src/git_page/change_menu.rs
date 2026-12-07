//! What a right click on a change in the Git page's list offers.

use gpui_kit::{
    ClipboardItem, Context, Window,
    component::menu::{PopupMenu, PopupMenuItem},
};
use vortex_git::Change;

use super::GitPage;

impl GitPage {
    /// What a right click on a change offers: its file, if it is still there,
    /// and its path.
    pub(super) fn change_menu(
        &self,
        change: &Change,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let file = self.openable(change, cx);
        let relative = change.path.to_string_lossy().into_owned();
        let page = cx.weak_entity();
        let change = change.clone();
        move |menu, _, _| {
            let Some(file) = file.clone() else {
                return menu.item(copy_path(&relative));
            };
            let (open, reveal) = (page.clone(), file);
            let open_change = change.clone();
            let name = if cfg!(target_os = "macos") {
                "Reveal in Finder"
            } else {
                "Open Containing Folder"
            };
            menu.item(PopupMenuItem::new("Open File").on_click(move |_, _, cx| {
                let _ = open.update(cx, |page, cx| page.open_change(&open_change, cx));
            }))
            .item(PopupMenuItem::new(name).on_click(move |_, _, cx| cx.reveal_path(&reveal)))
            .separator()
            .item(copy_path(&relative))
        }
    }
}

/// An item that puts the change's path on the clipboard.
fn copy_path(path: &str) -> PopupMenuItem {
    let path = path.to_owned();
    PopupMenuItem::new("Copy Path").on_click(move |_, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
    })
}
