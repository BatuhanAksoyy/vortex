//! What a right click opens on an added account in the panel.

use gpui_kit::prelude::*;
use gpui_kit::{
    SharedString, TestSupportExt as _, WeakEntity,
    component::menu::{ContextMenuExt as _, PopupMenuItem},
    div,
};

use crate::chat_view::ChatView;

/// A cover over the row that opens the menu, so the row's own click, which
/// switches to the account, stays as it is. `in_use` is the account the chat
/// runs with, which cannot be removed.
pub(super) fn cover(
    id: &str,
    in_use: bool,
    view: &WeakEntity<ChatView>,
) -> impl IntoElement + use<> {
    let (id, view) = (id.to_owned(), view.clone());
    div()
        .id(SharedString::from(format!("chat-account-menu-{id}")))
        .test_support()
        .absolute()
        .inset_0()
        .context_menu(move |menu, _, _| {
            let (id, view) = (id.clone(), view.clone());
            let (again, chat) = (id.clone(), view.clone());
            let sign_in = PopupMenuItem::new("Sign In Again").on_click(move |_, window, cx| {
                let _ = chat.update(cx, |view, cx| view.sign_in_again(&again, window, cx));
            });
            menu.item(sign_in).item(
                PopupMenuItem::new("Remove Account")
                    .disabled(in_use)
                    .on_click(move |_, window, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.confirm_remove_account(&id, window, cx);
                        });
                    }),
            )
        })
}
