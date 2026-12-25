//! The pages a chat opens over itself, and the subagents view, which can
//! stand beside it. While one is over the chat, the keyboard is its own:
//! Escape leaves it, and never stops the turn behind it. A card that asks
//! the user for something shows under the subagents view, not behind it.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyView, App, Context, Div, Entity, FocusHandle, Global, KeyDownEvent, Pixels,
    TestSupportExt, Window,
    component::{
        ActiveTheme,
        input::Escape,
        resizable::{ResizableState, h_resizable, resizable_panel},
        v_flex,
    },
    div, px,
};

use super::{ChatView, agents_dialog::AgentsDialog};
use crate::processes::ProcessesDialog;

/// The chat's width under which the subagents view goes over it.
const ROOM: f32 = 720.;
const CHAT_MIN_WIDTH: f32 = 360.;
const BESIDE_WIDTH: f32 = 380.;
const BESIDE_MIN_WIDTH: f32 = 260.;
/// The least the subagents view keeps above a card that asks.
const VIEW_MIN_HEIGHT: f32 = 120.;

/// Whether the subagents view stands beside the chat, as last chosen in any
/// chat, and how wide.
struct Beside {
    on: bool,
    width: Pixels,
}

impl Default for Beside {
    fn default() -> Self {
        Self {
            on: false,
            width: px(BESIDE_WIDTH),
        }
    }
}

impl Global for Beside {}

impl ChatView {
    pub(super) fn fits_beside(&self) -> bool {
        self.fit.room().width >= px(ROOM)
    }

    /// Whether the open subagents view stands beside the chat.
    pub(super) fn agents_beside(&self, cx: &App) -> bool {
        let chosen = cx.try_global::<Beside>().is_some_and(|beside| beside.on);
        chosen && self.agents.is_some() && self.fits_beside()
    }

    pub(super) fn put_agents_beside(on: bool, cx: &mut Context<Self>) {
        cx.default_global::<Beside>().on = on;
        cx.notify();
    }

    /// Where the keyboard goes in the topmost page over the chat.
    pub(super) fn page_focus(&self, cx: &App) -> Option<FocusHandle> {
        let agents = self.agents.as_ref().filter(|_| !self.agents_beside(cx));
        self.picture_focus()
            .or_else(|| self.pasted_focus(cx))
            .or_else(|| Some(self.processes_page.as_ref()?.0.read(cx).focus_handle()))
            .or_else(|| Some(agents?.read(cx).focus_handle()))
    }

    /// Escape pressed in the chat under a page is the page's.
    fn leave_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.close_picture(window, cx) || self.close_pasted(window, cx) {
            return true;
        }
        if let Some((page, _)) = &self.processes_page {
            page.update(cx, ProcessesDialog::back);
            return true;
        }
        let Some(agents) = self.agents.clone().filter(|_| !self.agents_beside(cx)) else {
            return false;
        };
        // It changes this chat, which is being changed now.
        window.defer(cx, move |window, cx| {
            agents.update(cx, |agents, cx| agents.back(window, cx));
        });
        true
    }

    /// The chat itself, under its pages.
    pub(super) fn under_pages(chat: Div, cx: &Context<Self>) -> Div {
        chat.capture_action(cx.listener(|this, _: &Escape, window, cx| {
            if this.leave_page(window, cx) {
                cx.stop_propagation();
            }
        }))
        .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" && this.leave_page(window, cx) {
                cx.stop_propagation();
            }
        }))
    }

    /// `chat`, with the subagents view where it was chosen to be. Over the
    /// chat it has `prompt` under it, which the chat then leaves out.
    pub(super) fn with_agents(
        &self,
        chat: Div,
        prompt: Option<AnyView>,
        cx: &Context<Self>,
    ) -> Div {
        let root = div().relative().size_full().child(self.fit.room_probe());
        match self.agents.clone() {
            Some(view) if self.agents_beside(cx) => root.child(beside(chat, view, cx)),
            Some(view) => root.child(chat).child(over(view, prompt, cx)),
            None => root.child(chat),
        }
    }
}

/// The backdrop keeps clicks from reaching the chat, while other chats stay
/// usable.
fn over(view: Entity<AgentsDialog>, prompt: Option<AnyView>, cx: &App) -> AnyElement {
    v_flex()
        .id("chat-agents-overlay")
        .test_support()
        .absolute()
        .inset_0()
        .p_3()
        .gap_2()
        .occlude()
        .bg(cx.theme().overlay)
        .child(
            div()
                .flex_1()
                .min_h(px(VIEW_MIN_HEIGHT))
                .w_full()
                .child(view),
        )
        .children(prompt.map(|prompt| v_flex().min_h_0().w_full().child(prompt)))
        .into_any_element()
}

fn beside(chat: Div, view: Entity<AgentsDialog>, cx: &App) -> AnyElement {
    let width = cx.global::<Beside>().width;
    h_resizable("chat-beside")
        .child(
            resizable_panel()
                .size_range(px(CHAT_MIN_WIDTH)..Pixels::MAX)
                .child(chat),
        )
        .child(
            resizable_panel()
                .size(width)
                .fixed()
                .size_range(px(BESIDE_MIN_WIDTH)..Pixels::MAX)
                .child(view),
        )
        .on_resize(
            |state: &Entity<ResizableState>, _: &mut Window, cx: &mut App| {
                if let Some(width) = state.read(cx).sizes().get(1).copied() {
                    cx.global_mut::<Beside>().width = width;
                }
            },
        )
        .into_any_element()
}
