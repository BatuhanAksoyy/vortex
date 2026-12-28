//! The folder's name in the title bar, which opens a menu to move about:
//! the window's sessions, the recent folders, opening a folder and a new
//! window.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, Context, Entity, WeakEntity,
    component::{
        ActiveTheme as _, Icon,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    div, img, px,
};
use vortex_chat::scale::{ScaledButton as _, ScaledIcon as _};

use super::Workspace;
use crate::{
    chat_panel::{ChatPanel, session_item},
    menu_label::{listing, truncated},
    project::folder_name,
};

const MENU_WIDTH: f32 = 280.;
/// Recent folders past this many are left to the projects page.
const RECENT_SHOWN: usize = 8;
/// The menu's rows beside the sessions and folders.
const OTHER_ROWS: usize = 6;

impl Workspace {
    /// The folders the switcher lists: the latest, and the one chats
    /// without a folder work in even when it is further back.
    fn switcher_folders(&self) -> Vec<PathBuf> {
        let mut folders = self.folders_to_pick();
        let own = self.default_folder.as_ref();
        let cut = folders.split_off(RECENT_SHOWN.min(folders.len()));
        folders.extend(cut.into_iter().find(|folder| Some(folder) == own));
        folders
    }

    /// Those that wait for the user first.
    fn sessions_to_list(&self, cx: &App) -> Vec<Entity<ChatPanel>> {
        let sessions = self.chats.iter().map(|tab| tab.panel.clone());
        let mut sessions: Vec<_> = sessions.collect();
        sessions.sort_by_key(|panel| !panel.read(cx).is_waiting(cx));
        sessions
    }

    pub(super) fn render_switcher(&self, name: String, cx: &Context<Self>) -> impl IntoElement {
        let sessions = self.sessions_to_list(cx);
        let recent = self.switcher_folders();
        let view = cx.entity().downgrade();
        Button::new("window-switcher")
            .ghost()
            .control()
            .tab_stop(false)
            .tooltip("Switch session or folder")
            .child(
                h_flex()
                    .gap_1()
                    .min_w_0()
                    .child(
                        // Its light ink on a dark theme, its dark ink on a light one.
                        img(if cx.theme().is_dark() {
                            "brand/mark-dark.svg"
                        } else {
                            "brand/mark-light.svg"
                        })
                        .flex_none()
                        // The drawing fills three quarters of its box.
                        .size(px(22.)),
                    )
                    .child(div().min_w_0().truncate().child(name))
                    .child(Icon::new(gpui_kit::assets::IconName::ChevronDown).in_row()),
            )
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, cx| {
                let rows = sessions.len() + recent.len() + OTHER_ROWS;
                let menu = listing(menu.min_w(px(MENU_WIDTH)), rows);
                let menu = sessions.iter().fold(menu.label("Sessions"), |menu, panel| {
                    menu.item(session_item(panel, true, cx))
                });
                let menu = recent
                    .iter()
                    .fold(menu.separator().label("Recent"), |menu, folder| {
                        menu.item(folder_item(folder, &view))
                    });
                menu.separator()
                    .item(command_item("Open folder…", &view, |this, window, cx| {
                        this.prompt_open_folder(window, cx);
                    }))
                    .item(PopupMenuItem::new("New window").on_click(|_, _, cx| {
                        crate::windows::open_another(cx);
                    }))
            })
    }
}

/// Goes to the next session that waits for the user, told of beside the
/// menu: its own tab may be out of sight.
pub(super) fn waiting_button(count: usize, cx: &Context<Workspace>) -> Option<Button> {
    let words = match count {
        0 => return None,
        1 => "1 waiting".to_owned(),
        count => format!("{count} waiting"),
    };
    Some(
        Button::new("window-waiting")
            .ghost()
            .control_labelled(gpui_kit::assets::IconName::CircleAlert, words)
            .text_color(cx.theme().warning)
            .tab_stop(false)
            .tooltip("Go to the next session waiting for you")
            .on_click(cx.listener(|this, _, window, cx| this.next_waiting_session(window, cx))),
    )
}

fn folder_item(folder: &Path, view: &WeakEntity<Workspace>) -> PopupMenuItem {
    let (path, view) = (folder.to_path_buf(), view.clone());
    let missing = !folder.is_dir();
    let mut name = folder_name(folder);
    if missing {
        name.push_str(" · Not available");
    }
    PopupMenuItem::element(truncated(name.into()))
        .disabled(missing)
        .icon(Icon::new(gpui_kit::assets::IconName::FolderOpen))
        .on_click(move |_, window, cx| {
            let _ = view.update(cx, |this, cx| this.open_folder(&path, window, cx));
        })
}

fn command_item(
    label: &'static str,
    view: &WeakEntity<Workspace>,
    act: fn(&mut Workspace, &mut gpui_kit::Window, &mut Context<Workspace>),
) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        let _ = view.update(cx, |this, cx| act(this, window, cx));
    })
}
