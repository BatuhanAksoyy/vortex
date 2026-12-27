//! The application menu bar: the system's standard menus, each item one of
//! Vortex's commands. Shown by macOS; other systems keep their own chrome.

use gpui_kit::{
    App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, actions,
    component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo},
};

use crate::commands::{
    CheckForUpdates, CloseEditor, NewWindow, NextEditor, OpenFolder, PreviousEditor, QuickOpen,
    Quit, Save, ShowChat, ShowCommands, ShowFiles, ShowGit, ShowSearch, ShowSettings,
    ShowShortcuts, SplitEditor, ToggleBrowser, ToggleSidePanel, ToggleTerminal, ZoomIn, ZoomOut,
    ZoomReset,
};

actions!(
    vortex_menu,
    [
        HideApp,
        HideOthers,
        ShowAll,
        Minimize,
        ZoomWindow,
        ToggleFullScreen,
    ]
);

/// Registers the menu-only commands and their standard macOS keys. Call
/// before the keymap is read, which keeps the bindings it finds.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &HideApp, cx: &mut App| cx.hide());
    cx.on_action(|_: &HideOthers, cx: &mut App| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx: &mut App| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx: &mut App| {
        with_active_window(cx, gpui_kit::Window::minimize_window);
    });
    cx.on_action(|_: &ZoomWindow, cx: &mut App| {
        with_active_window(cx, gpui_kit::Window::zoom_window);
    });
    cx.on_action(|_: &ToggleFullScreen, cx: &mut App| {
        with_active_window(cx, gpui_kit::Window::toggle_fullscreen);
    });
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-h", HideApp, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, None),
            KeyBinding::new("ctrl-cmd-f", ToggleFullScreen, None),
        ]);
    }
}

/// Deferred so the window is not borrowed by the dispatch that got here.
fn with_active_window(cx: &mut App, act: fn(&gpui_kit::Window)) {
    let Some(window) = cx.active_window() else {
        return;
    };
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, _| act(window));
    });
}

/// Sets the menu bar. Its items show the keys bound at the time, so this runs
/// again whenever the keymap is rebuilt.
pub fn set(cx: &App) {
    cx.set_menus(menus());
}

fn menus() -> Vec<Menu> {
    vec![
        Menu::new("Vortex").items([
            MenuItem::action("Settings…", ShowSettings),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Vortex", HideApp),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Vortex", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Window", NewWindow),
            MenuItem::action("Open Folder…", OpenFolder),
            MenuItem::action("Go to File…", QuickOpen),
            MenuItem::separator(),
            MenuItem::action("Save", Save),
            MenuItem::action("Close Editor", CloseEditor),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Search in Files", ShowSearch),
        ]),
        Menu::new("View").items([
            MenuItem::action("Show All Commands", ShowCommands),
            MenuItem::separator(),
            MenuItem::action("Session", ShowChat),
            MenuItem::action("Files", ShowFiles),
            MenuItem::action("Changes", ShowGit),
            MenuItem::separator(),
            MenuItem::action("Toggle Side Panel", ToggleSidePanel),
            MenuItem::action("Toggle Terminal", ToggleTerminal),
            MenuItem::action("Toggle Browser", ToggleBrowser),
            MenuItem::action("Split Editor", SplitEditor),
            MenuItem::separator(),
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Reset Zoom", ZoomReset),
            MenuItem::separator(),
            MenuItem::action("Toggle Full Screen", ToggleFullScreen),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", ZoomWindow),
            MenuItem::separator(),
            MenuItem::action("Next Editor", NextEditor),
            MenuItem::action("Previous Editor", PreviousEditor),
        ]),
        Menu::new("Help").items([MenuItem::action("Keyboard Shortcuts", ShowShortcuts)]),
    ]
}

#[cfg(test)]
mod tests {
    use super::menus;
    use gpui_kit::MenuItem;

    #[test]
    fn the_menu_bar_has_the_standard_menus() {
        let names: Vec<_> = menus().into_iter().map(|menu| menu.name).collect();
        assert_eq!(names, ["Vortex", "File", "Edit", "View", "Window", "Help"]);
    }

    #[test]
    fn edit_items_reach_the_system_text_fields_too() {
        let edit = menus().into_iter().nth(2).unwrap();
        let system = edit
            .items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    MenuItem::Action {
                        os_action: Some(_),
                        ..
                    }
                )
            })
            .count();
        assert_eq!(system, 6, "undo, redo, cut, copy, paste and select all");
    }
}
