//! The subagents view, opened over the chat whose button was pressed, or
//! beside it, where the list stands above the subagent picked instead:
//! every subagent of the conversation on the left, under the one that
//! started it, running ones first, and on the right the one picked, as a
//! chat of its own: what it was asked, its messages and tool calls, then its
//! report, under its model, context and usage. It follows the chat live.

mod card;
mod detail;
mod list;
mod map;
pub(super) mod tree;
mod types;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, KeyDownEvent, Pixels, Subscription, TestSupportExt,
    WeakEntity, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, IconName,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    px,
};

use super::ChatView;
use crate::{
    scale::ScaledButton as _,
    subagent_view::{self, state::State},
    transcript::{EntryId, Status, Subagents},
};

/// What the buttons in the view's corner take of the line under them.
const CORNER_ROOM: Pixels = px(60.);

/// Each is a step back from the one after it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    /// The list beside the subagent picked.
    List,
    Map,
    /// Over the map, of this agent or the conversation.
    Card(Option<EntryId>),
    /// The agent's, opened from its card.
    Transcript(EntryId),
    /// The kinds there are, beside the list.
    Types,
}

pub struct AgentsDialog {
    chat: WeakEntity<ChatView>,
    focus: FocusHandle,
    /// The subagent shown, the first in the list at first. It stays when
    /// the list moves on.
    selected: Option<EntryId>,
    /// The order the list keeps while the pointer is on it.
    held: Vec<EntryId>,
    page: Page,
    sections: card::Sections,
    types: types::Types,
    _chat_changed: Subscription,
}

impl AgentsDialog {
    pub fn new(chat: &Entity<ChatView>, shown: Option<EntryId>, cx: &mut Context<Self>) -> Self {
        Self {
            chat: chat.downgrade(),
            focus: cx.focus_handle(),
            selected: shown,
            held: Vec::new(),
            page: shown.map_or(Page::Types, |_| Page::List),
            sections: card::Sections::default(),
            types: types::Types::default(),
            _chat_changed: cx.observe(chat, |this, chat, cx| {
                this.follow(chat.read(cx).transcript.subagents());
                cx.notify();
            }),
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// Whether the conversation started no subagent yet.
    fn is_empty(&self, cx: &Context<Self>) -> bool {
        let chat = self.chat.upgrade();
        chat.is_none_or(|chat| chat.read(cx).transcript.subagents().len() == 0)
    }

    /// Another conversation has other subagents.
    fn follow(&mut self, agents: &Subagents) {
        if self.selected.is_none_or(|id| agents.get(id).is_none()) {
            self.selected = tree::order(agents, &[]).first().copied();
        }
    }

    fn hold(&mut self, hovered: bool, cx: &mut Context<Self>) {
        let chat = self.chat.upgrade().filter(|_| hovered);
        self.held = chat.map_or_else(Vec::new, |chat| {
            tree::order(chat.read(cx).transcript.subagents(), &self.held)
        });
        cx.notify();
    }

    fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self
            .chat
            .update(cx, |chat, cx| chat.close_agents(window, cx));
    }

    fn show_in_chat(&self, id: EntryId, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.chat.update(cx, |chat, cx| {
            if !chat.agents_beside(cx) {
                chat.close_agents(window, cx);
            }
            chat.reveal_subagent(id, cx);
        });
    }

    fn show(&mut self, id: EntryId, cx: &mut Context<Self>) {
        self.selected = Some(id);
        if matches!(self.page, Page::Transcript(_)) {
            self.page = Page::Transcript(id);
        }
        cx.notify();
    }

    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if page != Page::Map && !matches!(page, Page::Transcript(_)) {
            self.sections = card::Sections::default();
        }
        self.page = page;
        self.held.clear();
        // The button pressed is gone with its page, and Escape must not be.
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Escape: a page back, and from the first out of the view.
    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::List => self.close(window, cx),
            Page::Types if self.is_empty(cx) => self.close(window, cx),
            Page::Map | Page::Types => self.go(Page::List, window, cx),
            Page::Card(_) => self.go(Page::Map, window, cx),
            Page::Transcript(id) => self.go(Page::Card(Some(id)), window, cx),
        }
    }

    fn fold(&mut self, section: &str, open: bool, cx: &mut Context<Self>) {
        if section == "chat-agents-card-prompt" {
            self.sections.prompt = Some(open);
        } else {
            self.sections.calls = open;
        }
        cx.notify();
    }

    fn stop(&self, id: EntryId, cx: &mut Context<Self>) {
        let _ = self.chat.update(cx, |chat, cx| chat.stop_subagent(id, cx));
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(chat) = self.chat.upgrade() else {
            return;
        };
        let rows = tree::rows(chat.read(cx).transcript.subagents(), &self.held);
        let next = tree::step(&rows, self.selected, down);
        if let Some(id) = next {
            self.show(id, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => self.back(window, cx),
            "down" if self.page == Page::List => self.step(true, cx),
            "up" if self.page == Page::List => self.step(false, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for AgentsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let beside = self
            .chat
            .upgrade()
            .map(|chat| chat.read(cx).agents_beside(cx));
        let beside = beside.unwrap_or_default();
        let body = h_flex()
            .id("chat-agents-dialog")
            .test_support()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .relative()
            .size_full()
            .items_start()
            .bg(theme.popover)
            .when(!beside, |this| {
                this.rounded(theme.radius_lg)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
            })
            .text_sm();
        let Some(chat) = self.chat.upgrade() else {
            return body;
        };
        let chat = chat.read(cx);
        let shown = match self.page {
            Page::List => self.list_page(chat, beside, cx),
            Page::Map | Page::Card(_) => map::render(chat, cx),
            Page::Transcript(id) => self.transcript_page(id, chat, cx),
            Page::Types => self.types_page(chat, cx),
        };
        let card = match self.page {
            Page::Card(id) => card::render(id, chat, &self.chat, self.sections, cx),
            _ => None,
        };
        body.child(shown)
            .when(card.is_none(), |this| {
                this.child(corner(beside, chat.fits_beside(), cx))
            })
            .children(card)
    }
}

impl AgentsDialog {
    fn list_page(&self, chat: &ChatView, beside: bool, cx: &Context<Self>) -> AnyElement {
        let agents = chat.transcript.subagents();
        let listed = tree::rows(agents, &self.held);
        let selected = self
            .selected
            .and_then(|id| agents.get(id))
            .or_else(|| listed.first().map(|row| row.agent));
        let rows: Vec<AnyElement> = listed
            .iter()
            .map(|row| list::list_row(*row, selected.map(|agent| agent.id), cx))
            .collect();
        let typed = chat.backend.features().extensions;
        let detail = selected.map(|agent| detail::render(agent, chat, &self.chat, cx));
        let list = list::list(rows, subagent_view::summary(agents), (beside, typed), cx);
        if beside {
            list::stacked(list, detail).into_any_element()
        } else {
            list::panels(list, detail, chat, cx).into_any_element()
        }
    }

    fn transcript_page(&self, id: EntryId, chat: &ChatView, cx: &Context<Self>) -> AnyElement {
        let agent = chat.transcript.subagents().get(id);
        let back = Button::new("chat-agents-transcript-back")
            .ghost()
            .row_labelled(Lucide::ArrowLeft, "Back")
            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)));
        v_flex()
            .size_full()
            .child(h_flex().flex_none().p_2().child(back))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_start()
                    .children(agent.map(|agent| detail::render(agent, chat, &self.chat, cx))),
            )
            .into_any_element()
    }
}

/// The buttons over the view's top right corner.
fn corner(beside: bool, fits: bool, cx: &Context<AgentsDialog>) -> impl IntoElement + use<> {
    let (icon, tip) = if beside {
        (Lucide::Maximize, "Show over the session")
    } else {
        (Lucide::PanelRightOpen, "Open beside the session")
    };
    h_flex()
        .absolute()
        .top_2()
        .right_2()
        .when(fits, |this| {
            this.child(
                Button::new("chat-agents-beside")
                    .ghost()
                    .row_icon(icon)
                    .tooltip(tip)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let _ = this
                            .chat
                            .update(cx, |_, cx| ChatView::put_agents_beside(!beside, cx));
                    })),
            )
        })
        .child(
            Button::new("chat-agents-close")
                .ghost()
                .row_icon(IconName::Close)
                .tooltip("Close")
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
        )
}

fn main_state(chat: &ChatView) -> State {
    if chat.status() == Status::Running {
        State::Working
    } else {
        State::Idle
    }
}
