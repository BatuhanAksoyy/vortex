//! What a right click opens on a terminal's tab, and a middle click closes.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, MouseButton, SharedString, TestSupportExt as _, WeakEntity, Window,
    component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    div,
};

use super::{TerminalPanel, TerminalTabs, moving};

/// A cover over the tab that opens the menu and drags the tab, so the
/// tab's own clicks and its label stay as they are.
pub(super) fn cover(
    panel: &Entity<TerminalPanel>,
    number: u32,
    label: SharedString,
    cx: &Context<TerminalTabs>,
) -> impl IntoElement + use<> {
    let (panel, tabs) = (panel.clone(), cx.entity().downgrade());
    let cover = div().id(("terminal-tab-menu", number)).absolute().inset_0();
    moving::draggable(cover, &panel, label, cx)
        .test_support()
        .on_mouse_up(MouseButton::Middle, {
            let (panel, tabs) = (panel.clone(), tabs.clone());
            move |_, window, cx| {
                cx.stop_propagation();
                let _ = tabs.update(cx, |tabs, cx| tabs.close(&panel, window, cx));
            }
        })
        .context_menu(move |menu, _, cx| items(menu, &panel, &tabs, cx))
}

type Action =
    fn(&mut TerminalTabs, &Entity<TerminalPanel>, &mut Window, &mut Context<TerminalTabs>);

fn items(
    menu: PopupMenu,
    panel: &Entity<TerminalPanel>,
    tabs: &WeakEntity<TerminalTabs>,
    cx: &App,
) -> PopupMenu {
    let item = |label: &'static str, action: Action| {
        let (panel, tabs) = (panel.clone(), tabs.clone());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            let _ = tabs.update(cx, |tabs, cx| action(tabs, &panel, window, cx));
        })
    };
    let alone = tabs.upgrade().is_none_or(|tabs| tabs.read(cx).count() <= 1);
    menu.item(item("New Terminal", |tabs, _, window, cx| {
        tabs.new_tab(window, cx);
    }))
    .separator()
    .item(item("Close", TerminalTabs::close))
    .item(item("Close Others", TerminalTabs::remove_others).disabled(alone))
}
