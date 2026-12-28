//! The lists that lead to a session: a line of a menu that goes to it, and
//! the menu of a strip too short for its tabs.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Entity, SharedString, TestSupportExt as _,
    assets::IconName,
    component::{
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    div,
};
use vortex_chat::scale::ScaledButton as _;

use super::{ChatPanel, title::Front};
use crate::menu_label::{listing, truncated};

/// The line that goes to `panel`: its name, after its project's when
/// `of_project`, and how it stands.
pub(crate) fn session_item(panel: &Entity<ChatPanel>, of_project: bool, cx: &App) -> PopupMenuItem {
    let shown = panel.read(cx);
    let name = shown.full_name(of_project, cx);
    let (label, mark) = (truncated(name), shown.mark_shown(cx));
    let row = move |window: &mut gpui_kit::Window, cx: &mut App| {
        let mark = mark.map(|mark| {
            div()
                .id(mark.says())
                .test_support()
                .aria_label(mark.says())
                .child(mark.icon(cx))
        });
        let row = h_flex().w_full().gap_2().justify_between();
        row.child(label(window, cx)).children(mark)
    };
    let front = shown.tab.front != Front::No;
    let panel = panel.downgrade();
    PopupMenuItem::element(row)
        .checked(front)
        .on_click(move |_, window, cx| {
            let _ = panel.update(cx, |panel, cx| panel.come_forward(window, cx));
        })
}

impl ChatPanel {
    /// The conversation's name in full, after its project's when
    /// `of_project`.
    pub fn full_name(&self, of_project: bool, cx: &App) -> SharedString {
        let title = self.chat.read(cx).title().unwrap_or("New session");
        if of_project {
            format!("{} · {title}", self.project.read(cx).name()).into()
        } else {
            title.to_owned().into()
        }
    }

    /// Lists the strip's tabs while some are out of sight.
    pub(super) fn all_tabs(&self) -> Option<AnyElement> {
        let tabs = self.tab.strip.as_ref()?.crowd.clone()?;
        let of_project = !self.tab.among.one_project;
        let said = format!("All {} sessions", tabs.len());
        let button = Button::new("chat-all-tabs")
            .ghost()
            .control_icon(IconName::ChevronDown)
            .tab_stop(false)
            .tooltip(said)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                let menu = listing(menu, tabs.len());
                let tabs = tabs.iter().filter_map(gpui_kit::WeakEntity::upgrade);
                tabs.fold(menu, |menu, tab| {
                    menu.item(session_item(&tab, of_project, cx))
                })
            });
        Some(button.into_any_element())
    }
}
