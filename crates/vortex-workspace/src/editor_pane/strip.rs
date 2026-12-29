//! The strip of the open files' tabs, with the list of those it has no room
//! for and the buttons at its end.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, Context, Div, Entity, MouseButton, SharedString, Stateful, TestSupportExt as _,
    WeakEntity,
    assets::IconName as Lucide,
    base::Selectable as _,
    component::{
        ActiveTheme as _, Disableable as _, IconName,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        tab::{Tab, TabBar},
    },
    div,
};
use vortex_chat::scale::ScaledButton as _;

use super::{EditorPane, EditorTab, document::Document, tab_menu};
use crate::{
    commands::CloseEditor,
    file_icon,
    menu_label::{listing, truncated},
};

impl EditorPane {
    pub(super) fn render_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = self.active_document().map(Entity::entity_id);
        let at = self.active.zip(shown);
        let strip = self
            .strip
            .render(self.tab_bar(cx), at, None, cx.entity_id());
        tab_menu::strip(strip, cx)
    }

    /// Lists the open files while some of their tabs are out of sight.
    fn all_files(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.strip.is_crowded() {
            return None;
        }
        let files: Vec<_> = self.documents().map(Entity::downgrade).collect();
        let (pane, said) = (cx.weak_entity(), format!("All {} open files", files.len()));
        let button = Button::new("editor-all-files")
            .ghost()
            .control_icon(Lucide::ChevronDown)
            .tooltip(said);
        Some(
            button.dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                let menu = listing(menu, files.len());
                let files = files.iter().filter_map(WeakEntity::upgrade);
                files.fold(menu, |menu, file| match pane.upgrade() {
                    Some(pane) => menu.item(file_item(&file, &pane, cx)),
                    None => menu,
                })
            }),
        )
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> TabBar {
        let folders = self.tab_folders(cx).into_iter();
        let tabs = self.tabs.iter().zip(folders);
        let tabs: Vec<Tab> = tabs
            .map(|(tab, folder)| render_tab(tab, folder, cx))
            .collect();
        TabBar::new("editor-tabs")
            .when_some(self.active, TabBar::selected_index)
            .on_click(cx.listener(|this, ix: &usize, window, cx| this.activate(*ix, window, cx)))
            .children(tabs)
            .suffix(
                h_flex()
                    .px_2()
                    .gap_1()
                    .children(self.all_files(cx))
                    .children(self.preview_button(cx))
                    .child(self.changes_button(cx)),
            )
    }

    fn preview_button(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let document = self.active_document()?.read(cx);
        if !document.is_rendered() {
            return None;
        }
        let shown = document.shows_preview();
        let tooltip = if shown {
            "Show the source"
        } else {
            "Open preview"
        };
        Some(
            Button::new("editor-toggle-preview")
                .ghost()
                .control_icon(Lucide::BookOpen)
                .selected(shown)
                .tooltip(tooltip)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_preview(window, cx))),
        )
    }

    fn changes_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let document = self.active_document().map(|document| document.read(cx));
        let changed = document.is_some_and(Document::is_changed);
        let shown = document.is_some_and(Document::shows_changes);
        let tooltip = match (changed, shown) {
            (false, _) => "No changes since the last commit",
            (true, false) => "Show changes since the last commit",
            (true, true) => "Show the file",
        };
        Button::new("editor-toggle-changes")
            .ghost()
            .control_icon(Lucide::FileDiff)
            .selected(shown)
            .disabled(!changed)
            .tooltip(tooltip)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_changes(window, cx)))
    }
}

fn render_tab(tab: &EditorTab, folder: Option<String>, cx: &Context<EditorPane>) -> Tab {
    let read = tab.document.read(cx);
    let gone = if read.is_gone() { " (deleted)" } else { "" };
    let title = SharedString::from(format!("{}{gone}", read.title()));
    let unsaved = read.is_dirty();
    let icon = file_icon::file(read.title(), cx);
    let closed = tab.document.clone();
    let middle = closed.clone();
    tab_menu::marking(Tab::new(), &tab.document, cx)
        .on_mouse_up(
            MouseButton::Middle,
            cx.listener(move |this, _, window, cx| this.close(&middle, window, cx)),
        )
        .label(title)
        .children(folder.map(|folder| {
            div()
                .pl_1p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(folder)
        }))
        .prefix(div().pl_2().child(icon))
        .suffix(
            closing(tab.id, unsaved, cx).child(
                div().when(unsaved, shown_over).child(
                    Button::new(("close-editor-tab", tab.id))
                        .ghost()
                        .row_icon(IconName::Close)
                        .tooltip_with_action(
                            if unsaved { "Close (unsaved)" } else { "Close" },
                            &CloseEditor,
                            None,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close(&closed, window, cx);
                        })),
                ),
            ),
        )
}

const CLOSING: &str = "editor-tab-closing";

/// The close button's place, with a dot in it for an unsaved file until the
/// pointer is there.
fn closing(tab: u64, unsaved: bool, cx: &App) -> Stateful<Div> {
    let place = div()
        .id(("editor-tab-closing", tab))
        .group(CLOSING)
        .relative()
        .flex_none();
    if !unsaved {
        return place;
    }
    let dot = div()
        .id(("editor-tab-unsaved", tab))
        .test_support()
        .aria_label("Unsaved")
        .size_2()
        .rounded_full()
        .bg(cx.theme().foreground);
    place.child(
        h_flex()
            .absolute()
            .inset_0()
            .justify_center()
            .group_hover(CLOSING, |style| style.opacity(0.))
            .child(dot),
    )
}

/// Seen while the pointer is in the close button's place.
fn shown_over(button: Div) -> Div {
    button
        .opacity(0.)
        .group_hover(CLOSING, |style| style.opacity(1.))
}

/// The line of the list that goes to `file`, told from others of its name.
fn file_item(file: &Entity<Document>, pane: &Entity<EditorPane>, cx: &App) -> PopupMenuItem {
    let shown = pane.read(cx);
    let mark = if file.read(cx).is_dirty() { "● " } else { "" };
    let name = format!("{mark}{}", shown.name_of(file, cx));
    let front = shown.active_document() == Some(file);
    let (file, pane) = (file.downgrade(), pane.downgrade());
    PopupMenuItem::element(truncated(name.into()))
        .checked(front)
        .on_click(move |_, window, cx| {
            let _ = pane.update(cx, |pane, cx| {
                let at = pane.documents().position(|open| file == *open);
                if let Some(at) = at {
                    pane.activate(at, window, cx);
                }
            });
        })
}
