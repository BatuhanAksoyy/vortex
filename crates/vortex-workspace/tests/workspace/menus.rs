//! The menu bar: set once the keymap is read, its items run the commands.

use gpui_kit::{OwnedMenuItem, TestAppContext};

use super::super::project::*;

/// The action of the item `name` in the menu `menu`.
fn item(cx: &mut TestAppContext, menu: &str, name: &str) -> Box<dyn gpui_kit::Action> {
    let menus = cx.update(|cx| cx.get_menus()).expect("a menu bar");
    let menu = menus
        .into_iter()
        .find(|shown| shown.name.as_ref() == menu)
        .expect("the menu");
    menu.items
        .into_iter()
        .find_map(|item| match item {
            OwnedMenuItem::Action {
                name: shown,
                action,
                ..
            } if shown == name => Some(action),
            _ => None,
        })
        .expect("the item")
}

#[gpui_kit::test]
fn a_menu_item_runs_its_command(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    assert!(!has(cx, window, "terminal"));
    let toggle = item(cx, "View", "Toggle Terminal");
    cx.update(|cx| cx.dispatch_action(toggle.as_ref()));
    cx.run_until_parked();
    assert!(has(cx, window, "terminal"));
}
