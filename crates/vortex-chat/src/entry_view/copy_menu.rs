//! The menu a right click opens on a message.

use gpui_kit::{
    ClipboardItem, Context, Window,
    component::menu::{PopupMenu, PopupMenuItem},
};

/// A menu that copies `text`, the message's markdown source: what a
/// selection in the rendered text could not give back whole.
pub(super) fn copy_menu(
    text: String,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, _| {
        let text = text.clone();
        menu.item(
            PopupMenuItem::new("Copy Message").on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            }),
        )
    }
}
