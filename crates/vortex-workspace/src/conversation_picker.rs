//! The conversations page a chat opens from its name, over the chat like
//! its subagents and processes: the sidebar's conversations, searchable by
//! name, under the same day headings. A click switches to one.

mod worktrees;

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, FontWeight, KeyDownEvent,
    SharedString, Subscription, Task, TestSupportExt, Window,
    component::{
        ActiveTheme, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div, rems,
};
use vortex_agent::PastSession;
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};

use crate::session_list::{Elsewhere, SessionList, SessionListEvent, day_group, heading, stamp};

const SEARCH_REMS: f32 = 16.0;
const NONE_MATCH: &str = "No conversations match the search.";

pub enum ConversationPickerEvent {
    Pick {
        session: PastSession,
        /// The worktree it is held in, when not in the project's folder.
        worktree: Option<PathBuf>,
    },
    Close,
}

pub struct ConversationPicker {
    sessions: Entity<SessionList>,
    /// The conversation the chat shows, which is marked, not opened.
    current: Option<String>,
    search: Entity<InputState>,
    focus: FocusHandle,
    kept: Vec<worktrees::Kept>,
    kept_load: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<ConversationPickerEvent> for ConversationPicker {}

impl ConversationPicker {
    pub fn new(
        sessions: Entity<SessionList>,
        current: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search conversations"));
        let subscriptions = [
            cx.observe(&sessions, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self {
            sessions,
            current,
            search,
            focus: cx.focus_handle(),
            kept: Vec::new(),
            kept_load: None,
            _subscriptions: subscriptions,
        }
    }

    /// Focuses the page, not its search, as the processes page does, so
    /// Escape works at once.
    pub fn focus(page: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let focus = page.read(cx).focus.clone();
        window.focus(&focus, cx);
    }

    fn on_key(event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.emit(ConversationPickerEvent::Close);
            cx.stop_propagation();
        }
    }

    fn pick(&mut self, session: &PastSession, worktree: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.current.as_deref() == Some(session.id.as_str()) {
            cx.emit(ConversationPickerEvent::Close);
        } else {
            cx.emit(ConversationPickerEvent::Pick {
                session: session.clone(),
                worktree,
            });
        }
    }

    fn top_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_3()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Conversations"),
            )
            .child(
                div()
                    .id("conversations-search")
                    .test_support()
                    .w(rems(SEARCH_REMS))
                    .child(Input::new(&self.search).small().cleanable(true)),
            )
            .child(
                Button::new("conversations-close")
                    .ghost()
                    .row_icon(IconName::Close)
                    .tooltip("Close")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ConversationPickerEvent::Close))),
            )
    }

    /// One held in a `worktree`, given by its folder and branch, says which.
    fn row(
        &self,
        session: &PastSession,
        worktree: Option<(&Path, &str)>,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let current = self.current.as_deref() == Some(session.id.as_str());
        let running = self.sessions.read(cx).is_running(&session.id);
        let this = window.window_handle();
        let elsewhere = if crate::windows::showing_elsewhere(&session.id, this, cx).is_some() {
            Some(Elsewhere::Window)
        } else {
            session.open_elsewhere.then_some(Elsewhere::Program)
        };
        let hover = theme.secondary.opacity(0.5);
        let picked = session.clone();
        let folder = worktree.map(|(folder, _)| folder.to_path_buf());
        let branch = worktree.map(|(_, branch)| {
            div()
                .flex_none()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(branch.to_owned())
        });
        h_flex()
            .id(SharedString::from(format!("conversation-{}", session.id)))
            .test_support()
            .aria_label(SharedString::from(session.title.clone()))
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded(theme.radius)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .when(current, |this| {
                this.bg(theme.secondary).font_weight(FontWeight::MEDIUM)
            })
            .on_click(cx.listener(move |this, _, _, cx| this.pick(&picked, folder.clone(), cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(session.title.clone()),
            )
            .children(branch)
            .child(stamp(session, running, elsewhere, SystemTime::now(), cx))
            .into_any_element()
    }

    /// The conversations matching the search, under their day headings;
    /// those in worktrees come first.
    fn rows(&self, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let matches = |session: &PastSession| {
            query.is_empty() || session.title.to_lowercase().contains(&query)
        };
        let today = jiff::Zoned::now().date();
        let mut shown = self.kept_rows(matches, window, cx);
        let mut last_group = None;
        let sessions = self.sessions.read(cx).sessions();
        for session in sessions.iter().filter(|session| matches(session)) {
            let group = day_group(session.updated_at, today);
            if last_group != Some(group) {
                last_group = Some(group);
                shown.push(heading(group, cx).into_any_element());
            }
            shown.push(self.row(session, None, window, cx));
        }
        shown
    }

    /// What shows in place of rows: the list's own note, or that the
    /// search matches none.
    fn note(&self, none_shown: bool, cx: &App) -> Option<String> {
        let list = self.sessions.read(cx);
        list.note()
            .or_else(|| (none_shown && !list.sessions().is_empty()).then(|| NONE_MATCH.to_owned()))
    }
}

impl ConversationPicker {
    /// Says whose conversations are missing, with a way to read them again.
    fn unread(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let unread = self.sessions.read(cx).unread()?;
        let again = Button::new("conversations-again")
            .ghost()
            .xsmall()
            .label("Try Again")
            .on_click(cx.listener(|this, _, _, cx| {
                this.sessions
                    .update(cx, |_, cx| cx.emit(SessionListEvent::AskedAgain));
            }));
        Some(
            h_flex()
                .id("conversations-unread")
                .test_support()
                .aria_label(SharedString::from(unread.clone()))
                .gap_2()
                .px_2()
                .pt_3()
                .text_caption()
                .text_color(cx.theme().warning)
                .child(unread)
                .child(again),
        )
    }
}

impl Render for ConversationPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let rows = self.rows(window, cx);
        let note = self.note(rows.is_empty(), cx).map(|note| {
            div()
                .id("conversations-note")
                .test_support()
                .aria_label(SharedString::from(note.clone()))
                .px_2()
                .pt_3()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(note)
        });
        v_flex()
            .id("conversations")
            .test_support()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, event, _, cx| Self::on_key(event, cx)))
            .size_full()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_lg()
            .text_sm()
            .child(self.top_bar(cx))
            .child(
                v_flex()
                    .id("conversations-rows")
                    .flex_1()
                    .min_h_0()
                    .p_2()
                    .gap_0p5()
                    .overflow_y_scroll()
                    .children(self.unread(cx))
                    .children(note)
                    .children(rows),
            )
    }
}
