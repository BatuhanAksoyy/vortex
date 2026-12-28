//! What a right click on an open file's tab offers.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, Entity, MouseButton, MouseDownEvent, WeakEntity,
    Window,
    component::{
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
        tab::Tab,
    },
    div,
};

use super::{EditorPane, document::Document};
use crate::menu_label::REVEAL;

type Action = fn(&mut EditorPane, &Entity<Document>, &mut Window, &mut Context<EditorPane>);

/// `tab` telling the pane it is the one right-clicked, wherever on it: a
/// child of a tab covers its label only, not its icon and close button.
pub(super) fn marking(tab: Tab, document: &Entity<Document>, cx: &Context<EditorPane>) -> Tab {
    let document = document.clone();
    tab.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |this, _, _, _| this.menu_for = Some(document.clone())),
    )
}

/// `bar` with the menu of the tab right-clicked in it, and none beside the
/// tabs.
pub(super) fn strip(bar: AnyElement, cx: &Context<EditorPane>) -> impl IntoElement + use<> {
    let pane = cx.entity().downgrade();
    div()
        .id("editor-tab-strip")
        .flex_none()
        .w_full()
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                if this.menu_for.is_none() {
                    cx.stop_propagation();
                }
            }),
        )
        .child(bar)
        .context_menu(move |menu, _, cx| {
            let document = pane.update(cx, |pane, _| pane.menu_for.take());
            match document.ok().flatten() {
                Some(document) => items(menu, &document, &pane, cx),
                None => menu,
            }
        })
}

fn items(
    menu: PopupMenu,
    document: &Entity<Document>,
    pane: &WeakEntity<EditorPane>,
    cx: &App,
) -> PopupMenu {
    let item = |label: &'static str, action: Action| {
        let (pane, document) = (pane.clone(), document.clone());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            let _ = pane.update(cx, |pane, cx| action(pane, &document, window, cx));
        })
    };
    let alone = pane
        .upgrade()
        .is_none_or(|pane| pane.read(cx).tabs.len() <= 1);
    let menu = menu
        .item(item("Close", EditorPane::close))
        .item(item("Close others", EditorPane::close_others).disabled(alone))
        .item(item("Close all", |pane, _, window, cx| {
            pane.close_all(window, cx);
        }));
    let Some(path) = document.read(cx).path().map(Path::to_path_buf) else {
        return menu;
    };
    let relative = pane.upgrade().and_then(|pane| {
        let relative = path.strip_prefix(&pane.read(cx).root).ok()?;
        Some(vortex_sys::slashed(relative))
    });
    let copied = path.display().to_string();
    menu.separator()
        .item(PopupMenuItem::new(REVEAL).on_click(move |_, _, cx| cx.reveal_path(&path)))
        .item(copy("Copy path", copied))
        .when_some(relative, |menu, relative| {
            menu.item(copy("Copy relative path", relative))
        })
}

fn copy(label: &'static str, text: String) -> PopupMenuItem {
    PopupMenuItem::new(label).on_click(move |_, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
    })
}
