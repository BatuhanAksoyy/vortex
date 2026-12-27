//! The chat's buttons and meters, set out as the chats' look has them, and
//! the panel that changes the look.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, TestSupportExt,
    component::{
        IconName,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    px,
};

mod chips;
mod panel;

use crate::{
    chat_view::ChatView,
    look::{ChatLook, Item, Spot},
    scale::ScaledButton as _,
};

/// The least the strip's start keeps: a button and the gap after it.
const START_LEAST: f32 = 36.;

impl ChatView {
    pub(in crate::chat_view) fn render_spot(
        &self,
        spot: Spot,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = ChatLook::current(cx).clone();
        let items: Vec<AnyElement> = (look.items(spot).iter())
            .filter_map(|item| self.item_element(*item, cx))
            .collect();
        h_flex()
            .id(SharedString::from(format!("chat-spot-{}", spot.name())))
            .test_support()
            .gap_1()
            .flex_wrap()
            .min_w_0()
            .when(spot == Spot::BottomStart, |row| {
                if self.fit.is_tight() {
                    row.w_full()
                } else {
                    row.flex_1().min_w(px(START_LEAST))
                }
            })
            .children(items)
            .into_any_element()
    }

    fn item_element(&self, item: Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        match item {
            Item::Processes | Item::Account | Item::Usage | Item::NewChat => {
                self.title_item(item, cx)
            }
            Item::Attach
            | Item::Skills
            | Item::Hooks
            | Item::Mcp
            | Item::Mode
            | Item::Model
            | Item::Effort => self.choice_item(item, cx),
            Item::Agents | Item::Tokens | Item::Cache | Item::Context => self.meter_item(item, cx),
        }
    }

    fn title_item(&self, item: Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match item {
            Item::Processes => self.process_meter.clone()?.into_any_element(),
            Item::Account => self.account_button(cx).into_any_element(),
            Item::Usage => self.usage_element(cx),
            _ => Button::new("chat-new")
                .ghost()
                .control_icon(IconName::Plus)
                .accessibility_label("New conversation")
                .tooltip("New conversation")
                .on_click(cx.listener(|this, _, window, cx| this.ask_new_conversation(window, cx)))
                .into_any_element(),
        })
    }

    /// What the user added to the agent.
    fn extension_item(&self, item: Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.backend.features().extensions {
            return None;
        }
        Some(match item {
            Item::Skills => self.skills_button(cx).into_any_element(),
            Item::Hooks => self.hooks_button(cx).into_any_element(),
            _ => self.mcp_button(cx)?.into_any_element(),
        })
    }

    fn choice_item(&self, item: Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = cx.entity().downgrade();
        Some(match item {
            Item::Skills | Item::Hooks | Item::Mcp => return self.extension_item(item, cx),
            Item::Mode => self.mode_menu(&view).into_any_element(),
            Item::Model => self.model_menu(cx)?.into_any_element(),
            Item::Effort => self.effort_menu(&view)?.into_any_element(),
            _ => Self::attach_button(cx).into_any_element(),
        })
    }

    fn meter_item(&self, item: Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match item {
            Item::Agents => self.agents_button(cx).into_any_element(),
            Item::Tokens => self.tokens_button(cx)?.into_any_element(),
            Item::Cache if self.backend.features().prompt_cache => {
                self.cache_button(cx).into_any_element()
            }
            Item::Context => self.context_meter(cx)?.into_any_element(),
            _ => return None,
        })
    }
}
