//! The effort button in the composer strip: the model's efforts, and for a
//! harness or model that has them, ultracode and fast mode.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, Context, SharedString, WeakEntity,
    component::{
        ActiveTheme, Icon,
        button::{Button, ButtonVariants},
        menu::{DropdownMenu, PopupMenu, PopupMenuItem},
    },
    px,
};
use vortex_agent::{AgentEvent, Boosts, Effort, SessionCommand};

use super::{
    ChatEvent, ChatView,
    composer::{MENU_WIDTH, option_row},
};
use crate::{agent_state, scale::ScaledButton as _};

impl ChatView {
    /// Asks the agent for `effort`, as for a mode.
    pub fn set_effort(&mut self, effort: Effort, cx: &mut Context<Self>) {
        let before = self.agent.start_effort();
        self.agent.choose_effort(effort);
        if !self.send_command(SessionCommand::SetEffort(effort)) {
            self.agent.apply(&AgentEvent::EffortChanged(Some(effort)));
        }
        if self.agent.start_effort() != before {
            cx.emit(ChatEvent::ChoicesChanged);
        }
        cx.notify();
    }

    /// The effort the agent reported or the user chose; `None` until then,
    /// while the user's own settings decide it.
    #[must_use]
    pub fn known_effort(&self) -> Option<Effort> {
        self.agent.start_effort()
    }

    /// The effort the user chose here, for a chat opened beside this one.
    #[must_use]
    pub fn chosen_effort(&self) -> Option<Effort> {
        self.agent.chosen_effort()
    }

    /// Runs the chat with `effort` from its first process, as with
    /// [`Self::start_in_mode`].
    pub fn start_with_effort(&mut self, effort: Effort, cx: &mut Context<Self>) {
        if self.session.is_none() {
            self.agent.choose_effort(effort);
            self.agent.apply(&AgentEvent::EffortChanged(Some(effort)));
            cx.notify();
        }
    }

    /// Shown once the agent names the effort, for a model that takes one.
    pub(super) fn effort_menu(&self, view: &WeakEntity<Self>) -> Option<impl IntoElement> {
        let current = self.agent.effort();
        let efforts = self.agent.efforts().to_vec();
        let boosts = self.agent.boosts;
        if efforts.is_empty() || (current.is_none() && !self.backend.shows_default_effort()) {
            return None;
        }
        let offers = Offers {
            ultracode: self.backend.features().ultracode && efforts.contains(&Effort::Xhigh),
            fast: self.agent.selected_model().is_some_and(|model| model.fast),
        };
        let label = button_label(current, boosts, offers);
        let view = view.clone();
        Some(
            Button::new("chat-effort")
                .ghost()
                .control_fitted(
                    Icon::new(gpui_kit::assets::IconName::Brain),
                    label.clone(),
                    self.fit.is_compact(),
                )
                .tooltip(self.said_when_compact(&label, "Change effort"))
                .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                    let menu = menu.min_w(px(MENU_WIDTH));
                    let ultra = offers.ultracode && boosts.ultracode;
                    let menu = efforts.iter().fold(menu, |menu, effort| {
                        let checked = !ultra && Some(*effort) == current;
                        menu.item(effort_item(*effort, checked, &view))
                    });
                    boost_items(menu, boosts, offers, &view)
                }),
        )
    }
}

/// Ultracode after the efforts, as one more of them, and fast mode apart.
fn boost_items(
    mut menu: PopupMenu,
    boosts: Boosts,
    offers: Offers,
    view: &WeakEntity<ChatView>,
) -> PopupMenu {
    if offers.ultracode {
        let item = BoostItem {
            id: "chat-effort-ultracode",
            name: "Ultracode",
            description: "Extra high effort, with work spread over many subagents",
            checked: boosts.ultracode,
            next: Boosts {
                ultracode: true,
                ..boosts
            },
        };
        menu = menu.item(boost_item(item, view));
    }
    if offers.fast {
        let item = BoostItem {
            id: "chat-fast-mode",
            name: "Fast mode",
            description: "Faster replies, billed as extra usage",
            checked: boosts.fast,
            next: Boosts {
                fast: !boosts.fast,
                ..boosts
            },
        };
        menu = menu.separator().item(boost_item(item, view));
    }
    menu
}

/// What the menu offers beside the efforts.
#[derive(Clone, Copy)]
struct Offers {
    ultracode: bool,
    fast: bool,
}

/// What the button reads: the effort or ultracode, and fast mode while on,
/// since it costs more.
fn button_label(current: Option<Effort>, boosts: Boosts, offers: Offers) -> SharedString {
    let effort = if offers.ultracode && boosts.ultracode {
        "Ultracode"
    } else {
        current.map_or("Default effort", agent_state::effort_label)
    };
    if offers.fast && boosts.fast {
        format!("{effort} · Fast").into()
    } else {
        effort.into()
    }
}

fn effort_item(effort: Effort, checked: bool, view: &WeakEntity<ChatView>) -> PopupMenuItem {
    let view = view.clone();
    let id = SharedString::from(format!("chat-effort-{effort:?}"));
    let (name, description) = (
        agent_state::effort_label(effort),
        agent_state::effort_description(effort),
    );
    PopupMenuItem::element(move |_, cx| {
        option_row(
            id.clone(),
            name.into(),
            description.into(),
            cx.theme().muted_foreground,
        )
    })
    .checked(checked)
    .on_click(move |_, window, cx| {
        let _ = view.update(cx, |view, cx| {
            // Picking an effort leaves ultracode, as in the CLI.
            let boosts = Boosts {
                ultracode: false,
                ..view.agent.boosts
            };
            view.set_boosts(boosts, window, cx);
            view.set_effort(effort, cx);
        });
    })
}

/// A menu item that switches the chat to `next`.
#[derive(Clone, Copy)]
struct BoostItem {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    checked: bool,
    next: Boosts,
}

fn boost_item(item: BoostItem, view: &WeakEntity<ChatView>) -> PopupMenuItem {
    let BoostItem {
        id,
        name,
        description,
        checked,
        next,
    } = item;
    let view = view.clone();
    PopupMenuItem::element(move |_, cx| {
        option_row(
            id.into(),
            name.into(),
            description.into(),
            cx.theme().muted_foreground,
        )
    })
    .checked(checked)
    .on_click(move |_, window, cx| {
        let _ = view.update(cx, |view, cx| view.set_boosts(next, window, cx));
    })
}
