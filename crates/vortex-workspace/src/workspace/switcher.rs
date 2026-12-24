//! The folder's name in the title bar, which opens a menu to move about:
//! the window's sessions, the recent folders, opening a folder and a new
//! window.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, Context, SharedString, TestSupportExt as _, WeakEntity,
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
    chat_panel::{ChatPanel, Mark},
    menu_label::truncated,
    project::folder_name,
};

const MENU_WIDTH: f32 = 280.;
/// Recent folders past this many are left to the projects page.
const RECENT_SHOWN: usize = 8;
/// Sessions and folders past this many make the menu scroll.
const SCROLLED_PAST: usize = 14;

/// A session as the menu lists it.
struct Shown {
    panel: WeakEntity<ChatPanel>,
    label: SharedString,
    active: bool,
    mark: Option<Mark>,
}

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
    fn sessions_shown(&self, cx: &App) -> Vec<Shown> {
        let mut sessions: Vec<Shown> = self
            .chats
            .iter()
            .map(|tab| {
                let panel = tab.panel.read(cx);
                let title = panel.chat().read(cx).title().unwrap_or("New session");
                Shown {
                    panel: tab.panel.downgrade(),
                    label: format!("{} · {title}", panel.project().read(cx).name()).into(),
                    active: self.active_chat.as_ref() == Some(&tab.panel),
                    mark: panel.mark_shown(cx),
                }
            })
            .collect();
        sessions.sort_by_key(|shown| shown.mark != Some(Mark::Waiting));
        sessions
    }

    pub(super) fn render_switcher(&self, name: String, cx: &Context<Self>) -> impl IntoElement {
        let sessions = self.sessions_shown(cx);
        let recent = self.switcher_folders();
        let view = cx.entity().downgrade();
        Button::new("window-switcher")
            .ghost()
            .control()
            .tab_stop(false)
            .tooltip("Switch Session or Folder")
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
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                let menu = menu.min_w(px(MENU_WIDTH));
                // Scrolled only when it cannot fit: a menu that fits, near
                // the limit, would otherwise scroll by a few pixels.
                let menu = if sessions.len() + recent.len() > SCROLLED_PAST {
                    menu.max_h(px(560.)).scrollable(true)
                } else {
                    menu
                };
                let menu = sessions.iter().fold(menu.label("Sessions"), |menu, shown| {
                    menu.item(session_item(shown, &view))
                });
                let menu = recent
                    .iter()
                    .fold(menu.separator().label("Recent"), |menu, folder| {
                        menu.item(folder_item(folder, &view))
                    });
                menu.separator()
                    .item(command_item("Open Folder…", &view, |this, window, cx| {
                        this.prompt_open_folder(window, cx);
                    }))
                    .item(PopupMenuItem::new("New Window").on_click(|_, _, cx| {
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
            .tooltip("Go to the Next Session Waiting for You")
            .on_click(cx.listener(|this, _, window, cx| this.next_waiting_session(window, cx))),
    )
}

fn session_item(shown: &Shown, view: &WeakEntity<Workspace>) -> PopupMenuItem {
    let (panel, view) = (shown.panel.clone(), view.clone());
    let (label, mark) = (truncated(shown.label.clone()), shown.mark);
    let row = move |window: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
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
    PopupMenuItem::element(row)
        .checked(shown.active)
        .on_click(move |_, window, cx| {
            let Some(panel) = panel.upgrade() else {
                return;
            };
            let _ = view.update(cx, |this, cx| this.show_chat_panel(&panel, window, cx));
        })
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
