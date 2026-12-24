//! What a right click on a change in the Git page's list offers.

use gpui_kit::prelude::*;
use gpui_kit::{
    ClipboardItem, Context, WeakEntity, Window,
    component::menu::{PopupMenu, PopupMenuItem},
};
use vortex_git::{Area, Change};

use super::{GitPage, committing::Done, discarding::can_discard};
use crate::menu_label::REVEAL;

impl GitPage {
    /// What a right click on a change offers: its file, if it is still there,
    /// what git can do with it, and its path.
    pub(super) fn change_menu(
        &self,
        change: &Change,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let file = self.openable(change, cx);
        let relative = vortex_sys::slashed(&change.path);
        let page = cx.weak_entity();
        let change = change.clone();
        move |menu, _, _| {
            let stage = if change.area == Area::Staged {
                "Unstage"
            } else {
                "Stage"
            };
            let menu = menu.when_some(file.clone(), |menu, file| {
                menu.item(item("Open File", &page, &change, GitPage::open))
                    .item(
                        PopupMenuItem::new(REVEAL).on_click(move |_, _, cx| cx.reveal_path(&file)),
                    )
                    .separator()
            });
            menu.item(item(stage, &page, &change, GitPage::stage_one))
                .when(can_discard(change.area), |menu| {
                    menu.item(item("Discard Changes…", &page, &change, discard_one))
                })
                .when(change.area == Area::Untracked, |menu| {
                    menu.item(item("Add to .gitignore", &page, &change, GitPage::ignore))
                })
                .separator()
                .item(copy_path(&relative))
        }
    }

    fn open(&mut self, change: &Change, _: &mut Window, cx: &mut Context<Self>) {
        self.open_change(change, cx);
    }

    fn stage_one(&mut self, change: &Change, window: &mut Window, cx: &mut Context<Self>) {
        self.stage(vec![change.clone()], window, cx);
    }

    fn ignore(&mut self, change: &Change, window: &mut Window, cx: &mut Context<Self>) {
        // From the top, so that only this file is meant.
        let name = format!("/{}", vortex_sys::slashed(&change.path));
        self.write(window, cx, Done::Staging, move |root| {
            Ok(vortex_git::ignore(root, &[name])?)
        });
    }
}

fn discard_one(_: &mut GitPage, change: &Change, window: &mut Window, cx: &mut Context<GitPage>) {
    GitPage::ask_discard(vec![change.clone()], window, cx);
}

type Act = fn(&mut GitPage, &Change, &mut Window, &mut Context<GitPage>);

/// An item that does `act` with `change` on the page.
fn item(
    label: &'static str,
    page: &WeakEntity<GitPage>,
    change: &Change,
    act: Act,
) -> PopupMenuItem {
    let (page, change) = (page.clone(), change.clone());
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        let _ = page.update(cx, |page, cx| act(page, &change, window, cx));
    })
}

/// An item that puts the change's path on the clipboard.
fn copy_path(path: &str) -> PopupMenuItem {
    let path = path.to_owned();
    PopupMenuItem::new("Copy Path").on_click(move |_, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
    })
}
