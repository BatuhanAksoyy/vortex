//! The buttons at the end of a chat's tab bar. In a narrow chat they share
//! one menu, so the tab beside them keeps room for its name.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, Context, WeakEntity, Window,
    assets::IconName,
    component::{
        Icon,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
    },
};
use vortex_chat::scale::ScaledButton as _;

use super::{ChatPanel, ChatPanelEvent};

type Act = fn(&mut ChatPanel, &mut Window, &mut Context<ChatPanel>);

/// Each action: its button's id, icon and words, and what it does.
const ACTIONS: [(&str, IconName, &str, Act); 4] = [
    ("chat-new-tab", IconName::Plus, "New session", |_, _, cx| {
        cx.emit(ChatPanelEvent::NewTab);
    }),
    (
        "chat-new-worktree",
        IconName::GitBranch,
        "New session in a worktree",
        |_, _, cx| cx.emit(ChatPanelEvent::NewWorktree),
    ),
    (
        "chat-commit-settings",
        IconName::GitCommitHorizontal,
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
    /// A button for each action, or in a narrow chat one menu of them.
    pub(super) fn tab_actions(&self, cx: &Context<Self>) -> AnyElement {
        if self.chat.read(cx).is_compact() {
            return Self::actions_menu(cx);
        }
        h_flex()
            .gap_1()
            .children(ACTIONS.map(|(id, icon, words, act)| {
                Button::new(id)
                    .ghost()
                    .control_icon(Icon::new(icon))
                    .tab_stop(false)
                    .tooltip(words)
                    .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
            }))
            .into_any_element()
    }

    fn actions_menu(cx: &Context<Self>) -> AnyElement {
        let panel = cx.entity().downgrade();
        Button::new("chat-tab-actions")
            .ghost()
            .control_icon(Icon::new(IconName::Ellipsis))
            .tab_stop(false)
            .tooltip("Session actions")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                ACTIONS.iter().fold(menu, |menu, &(_, icon, words, act)| {
                    menu.item(item(&panel, icon, words, act))
                })
            })
            .into_any_element()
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
