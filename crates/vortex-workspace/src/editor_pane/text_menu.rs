//! What a right click in the text offers.

use gpui_kit::{
    App, Entity,
    component::{
        input::{Copy, Cut, EditorState, Paste, Search, SelectAll},
        native_menu::NativeMenu,
    },
};

use crate::commands::{AddSelectionToMessage, GoToLine, ToggleComment};

/// `edited` is whether the text may be changed.
pub(super) fn items(
    menu: NativeMenu,
    editor: &Entity<EditorState>,
    edited: bool,
    cx: &App,
) -> NativeMenu {
    let selected = !editor.read(cx).selected_range().is_empty();
    menu.menu_with_disabled("Cut", !(edited && selected), Box::new(Cut))
        .menu_with_disabled("Copy", !selected, Box::new(Copy))
        .menu_with_disabled("Paste", !edited, Box::new(Paste))
        .menu("Select All", Box::new(SelectAll))
        .separator()
        .menu_with_disabled(
            "Add Selection to Message",
            !selected,
            Box::new(AddSelectionToMessage),
        )
        .separator()
        .menu("Find", Box::new(Search))
        .menu("Go to Line…", Box::new(GoToLine))
        .menu_with_disabled("Toggle Comment", !edited, Box::new(ToggleComment))
}
