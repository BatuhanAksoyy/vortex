//! What an added account's menu offers in the panel: on a right click
//! anywhere on its row, and on the button at the row's end.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, SharedString, TestSupportExt as _, WeakEntity,
    assets::IconName as Lucide,
    component::{
        button::{Button, ButtonVariants},
        menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    },
    div,
};

use super::Row;
use crate::{chat_view::ChatView, scale::ScaledButton as _};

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
        .context_menu(move |menu, _, _| items(menu, &id, in_use, &view))
}

/// The button at the row's end, over the cover.
pub(super) fn button(
    row: &Row,
    in_use: bool,
    view: &WeakEntity<ChatView>,
) -> impl IntoElement + use<> {
    let (id, view) = (row.id.clone(), view.clone());
    // The row under it switches to the account on a click.
    div()
        .relative()
        .flex_none()
        .occlude()
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            Button::new(SharedString::from(format!("chat-account-more-{id}")))
                .ghost()
                .row_icon(Lucide::Ellipsis)
                .accessibility_label(format!("More for {}", row.name))
                .tooltip("Sign in again or remove")
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                    items(menu, &id, in_use, &view)
                }),
        )
}

fn items(menu: PopupMenu, id: &str, in_use: bool, view: &WeakEntity<ChatView>) -> PopupMenu {
    let (again, chat) = (id.to_owned(), view.clone());
    let sign_in = PopupMenuItem::new("Sign In Again").on_click(move |_, window, cx| {
        let _ = chat.update(cx, |view, cx| view.sign_in_again(&again, window, cx));
    });
    let (id, view) = (id.to_owned(), view.clone());
    let remove = PopupMenuItem::new("Remove Account")
        .disabled(in_use)
        .on_click(move |_, window, cx| {
            let _ = view.update(cx, |view, cx| {
                view.confirm_remove_account(&id, window, cx);
            });
        });
    menu.item(sign_in).item(remove).when(in_use, |menu| {
        menu.label("In use here; switch to another account to remove it")
    })
}
