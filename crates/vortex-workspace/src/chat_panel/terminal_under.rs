//! The terminals under a chat, while split chats each have their own.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, Pixels,
    component::{
        ActiveTheme,
        resizable::{ResizableState, resizable_panel, v_resizable},
    },
    div, px,
};

use super::{ChatPanel, ChatPanelEvent};
use crate::terminal::TerminalTabs;

/// Lower, the chat or its terminal cannot be used.
const TERMINAL_MIN_HEIGHT: f32 = 120.;

impl ChatPanel {
    /// Draws `tabs` under the chat, `height` tall at first; `None` draws none.
    pub fn set_terminal_under(
        &mut self,
        tabs: Option<Entity<TerminalTabs>>,
        height: Pixels,
        cx: &mut Context<Self>,
    ) {
        let under = tabs.map(|tabs| (tabs, height));
        let same = |a: &Option<(Entity<TerminalTabs>, Pixels)>| a.as_ref().map(|(t, _)| t.clone());
        if same(&self.terminal_under) != same(&under) {
            self.terminal_under = under;
            cx.notify();
        }
    }

    /// The chat, with its terminal under it while it has one there.
    pub(super) fn render_chat(&self, cx: &mut Context<Self>) -> AnyElement {
        let chat = div().size_full().child(self.chat.clone());
        let Some((tabs, height)) = self.terminal_under.clone() else {
            return chat.into_any_element();
        };
        let resized = cx.listener(|_, state: &Entity<ResizableState>, _, cx| {
            if let Some(height) = state.read(cx).sizes().get(1).copied() {
                cx.emit(ChatPanelEvent::TerminalResized(f32::from(height)));
            }
        });
        v_resizable("chat-over-terminal")
            .child(
                resizable_panel()
                    .size_range(px(TERMINAL_MIN_HEIGHT)..Pixels::MAX)
                    .child(chat),
            )
            .child(
                resizable_panel()
                    .size(height)
                    .fixed()
                    .size_range(px(TERMINAL_MIN_HEIGHT)..Pixels::MAX)
                    .child(
                        div()
                            .size_full()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .child(tabs),
                    ),
            )
            .on_resize(resized)
            .into_any_element()
    }
}
