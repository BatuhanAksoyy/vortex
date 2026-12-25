//! What a right click opens on a terminal's tab, and a middle click closes.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, MouseButton, SharedString, TestSupportExt as _, WeakEntity, Window,
    component::{
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
        tooltip::Tooltip,
    },
    div,
};

use super::{TerminalPanel, TerminalPanelEvent, TerminalTabs, moving};
use crate::{
    name_prompt::{self, Question},
    row_tip,
};

/// A cover over the tab that opens the menu and drags the tab, so the
/// tab's own clicks and its label stay as they are. It shows the tip too,
/// which the menu keeps away.
pub(super) fn cover(
    panel: &Entity<TerminalPanel>,
    [label, tip]: [SharedString; 2],
    cx: &Context<TerminalTabs>,
) -> impl IntoElement + use<> {
    let (panel, tabs) = (panel.clone(), cx.entity().downgrade());
    let number = panel.read(cx).number();
    let cover = div().id(("terminal-tab-menu", number)).absolute().inset_0();
    let cover = row_tip::beside_menu(cover, move |window, cx| {
        Tooltip::new(tip.clone()).build(window, cx)
    });
    moving::draggable(cover, &panel, label, cx)
        .test_support()
        .on_mouse_up(MouseButton::Middle, {
            let (panel, tabs) = (panel.clone(), tabs.clone());
            move |_, window, cx| {
                cx.stop_propagation();
                let _ = tabs.update(cx, |tabs, cx| tabs.close(&panel, window, cx));
            }
        })
        .on_click({
            let (panel, tabs) = (panel.clone(), tabs.clone());
            move |event, window, cx| {
                if event.click_count() == 2 {
                    let _ = tabs.update(cx, |_, cx| rename(&panel, window, cx));
                }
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
    .item(item("Rename…", |_, panel, window, cx| {
        rename(panel, window, cx);
    }))
    .separator()
    .item(item("Close", TerminalTabs::close))
    .item(item("Close Others", TerminalTabs::remove_others).disabled(alone))
}

/// Asks what to call the terminal; an empty name goes back to what runs in
/// it.
fn rename(panel: &Entity<TerminalPanel>, window: &mut Window, cx: &mut Context<TerminalTabs>) {
    let question = Question {
        title: format!("Name of Terminal {}", panel.read(cx).number()).into(),
        action: "Rename",
        initial: panel.read(cx).work.name.clone().unwrap_or_default(),
    };
    let panel = panel.downgrade();
    let answer = move |name: &str, _: &mut Window, cx: &mut App| {
        let name = name.trim();
        let name = (!name.is_empty()).then(|| name.to_owned());
        panel.update(cx, |panel, cx| {
            panel.work.name = name;
            cx.emit(TerminalPanelEvent::WorkChanged);
        })
    };
    name_prompt::ask(question, answer, window, cx);
}
