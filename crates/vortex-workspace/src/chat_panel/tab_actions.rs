//! The buttons at the end of a chat's tab bar, which its menu has as well. A
//! narrow chat has only the menu, so the tab keeps room for its name.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, WeakEntity, Window,
    assets::IconName,
    component::{
        Icon,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{PopupMenu, PopupMenuItem},
    },
};
use vortex_chat::scale::ScaledButton as _;

use super::{ChatPanel, ChatPanelEvent};

type Act = fn(&mut ChatPanel, &mut Window, &mut Context<ChatPanel>);

/// Each action: its button's id, icon and words, and what it does.
const ACTIONS: [(&str, IconName, &str, Act); 5] = [
    ("chat-new-tab", IconName::Plus, "New session", |_, _, cx| {
        cx.emit(ChatPanelEvent::NewTab);
    }),
    (
        "chat-new-worktree",
        IconName::FolderGit2,
        "New session in a worktree",
        |_, _, cx| cx.emit(ChatPanelEvent::NewWorktree),
    ),
    (
        "chat-worktree-from",
        IconName::GitBranchPlus,
        "New session in a worktree from…",
        |_, _, cx| cx.emit(ChatPanelEvent::NewWorktreeFrom),
    ),
    (
        "chat-commit-settings",
        IconName::Settings2,
        "Commit settings",
        |this, window, cx| this.open_commit_settings(window, cx),
    ),
    (
        "chat-split-right",
        IconName::Columns2,
        "Split right",
        |_, _, cx| {
            cx.emit(ChatPanelEvent::SplitRight);
        },
    ),
];

impl ChatPanel {
    /// The list of the strip's tabs, and a button for each action; none of
    /// those in a narrow chat, whose bar has them in its menu.
    pub(super) fn tab_actions(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if self.chat.read(cx).is_compact() {
            return self.all_tabs();
        }
        let buttons = ACTIONS.map(|(id, icon, words, act)| {
            Button::new(id)
                .ghost()
                .control_icon(Icon::new(icon))
                .tooltip(words)
                .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
        });
        let bar = h_flex().gap_1().children(self.all_tabs());
        Some(bar.children(buttons).into_any_element())
    }

    pub(super) fn in_menu(menu: PopupMenu, cx: &Context<Self>) -> PopupMenu {
        let panel = cx.entity().downgrade();
        let menu = ACTIONS.iter().fold(menu, |menu, &(_, icon, words, act)| {
            menu.item(item(&panel, icon, words, act))
        });
        menu.item(item(&panel, IconName::Rows2, "Split down", |_, _, cx| {
            cx.emit(ChatPanelEvent::SplitDown);
        }))
    }
}

fn item(
    panel: &WeakEntity<ChatPanel>,
    icon: IconName,
    words: &'static str,
    act: Act,
) -> PopupMenuItem {
    let panel = panel.clone();
    PopupMenuItem::new(words)
        .icon(icon)
        .on_click(move |_, window, cx| {
            let _ = panel.update(cx, |this, cx| act(this, window, cx));
        })
}
