//! The conversations page a chat opens from its name, over the chat like
//! its subagents and processes: the project's conversations under day
//! headings, searchable by name and by what was said. A click switches to
//! one.

mod archive;
mod choosing;
mod deleting;
mod lifespan;
mod menu;
mod row;
mod same_name;
mod search;
mod worktrees;

use std::path::PathBuf;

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
use vortex_chat::{
    Backends,
    scale::{ScaledButton as _, ScaledText as _},
};

use crate::session_list::{SessionList, SessionListEvent, day_group, heading};

const SEARCH_REMS: f32 = 16.0;
const NONE_MATCH: &str = "No conversations match the search.";
const LOOKING: &str = "Looking in what was said…";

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
    /// The folder whose conversations these are, and who holds them.
    project: PathBuf,
    backends: Option<Backends>,
    /// Those held in the worktrees.
    kept: Vec<menu::Held>,
    kept_load: Option<Task<()>>,
    told: search::Told,
    lifespans: Vec<lifespan::Of>,
    /// Those chosen to be deleted together, the last chosen last.
    chosen: Vec<String>,
    /// Whether the archived ones show.
    archived_shown: bool,
    said: same_name::Said,
    /// Whether the rows say whose each is: more than one harness has some.
    several: bool,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<ConversationPickerEvent> for ConversationPicker {}

impl ConversationPicker {
    pub fn new(
        sessions: Entity<SessionList>,
        current: Option<String>,
        project: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search conversations"));
        let subscriptions = [
            cx.observe(&sessions, |this, _, cx| {
                this.name_kept(cx);
                this.tell_apart(cx);
                cx.notify();
            }),
            cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    // What no longer shows must not be deleted unseen.
                    this.choose_none(cx);
                    this.look(cx);
                }
            }),
        ];
        Self {
            sessions,
            current,
            search,
            focus: cx.focus_handle(),
            project,
            backends: None,
            kept: Vec::new(),
            kept_load: None,
            told: search::Told::default(),
            lifespans: Vec::new(),
            chosen: Vec::new(),
            archived_shown: false,
            said: same_name::Said::default(),
            several: false,
            _subscriptions: subscriptions,
        }
    }

    /// Reads from `backends` what the project's own list does not hold.
    pub fn reading(mut self, backends: Option<Backends>, cx: &mut Context<Self>) -> Self {
        self.backends = backends;
        self.read_worktrees(cx);
        self.read_lifespans(cx);
        self.tell_apart(cx);
        self
    }

    /// The page, not its search, as the processes page does, so Escape
    /// works at once.
    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// Leaves what is chosen first, then the page.
    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.chosen.is_empty() {
            cx.emit(ConversationPickerEvent::Close);
        } else {
            self.choose_none(cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            self.back(cx);
            cx.stop_propagation();
        }
    }

    fn pick(&mut self, held: &menu::Held, cx: &mut Context<Self>) {
        self.bring_back(held, cx);
        if self.current.as_deref() == Some(held.session.id.as_str()) {
            cx.emit(ConversationPickerEvent::Close);
        } else {
            cx.emit(ConversationPickerEvent::Pick {
                session: held.session.clone(),
                worktree: held.worktree.as_ref().map(|tree| tree.folder.clone()),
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

    /// The conversations matching the search, under their day headings;
    /// those in worktrees come first, the archived ones last.
    fn rows(&self, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let today = jiff::Zoned::now().date();
        let (listed, archived) = self.matching(cx);
        let mut shown = Vec::new();
        let mut last_group = None;
        for held in &listed {
            let group = match held.worktree {
                Some(_) => "In worktrees",
                None => day_group(held.session.updated_at, today),
            };
            if last_group != Some(group) {
                last_group = Some(group);
                shown.push(heading(group, cx).into_any_element());
            }
            shown.push(self.row(held, window, cx));
        }
        shown.extend(self.archived_rows(&archived, window, cx));
        shown
    }

    /// What shows in place of rows: the list's own note, or that the
    /// search matches none.
    fn note(&self, none_shown: bool, cx: &App) -> Option<String> {
        let list = self.sessions.read(cx);
        let none_match = none_shown && !list.sessions().is_empty();
        let none = if self.told.is_looking() {
            LOOKING
        } else {
            NONE_MATCH
        };
        list.note().or_else(|| none_match.then(|| none.to_owned()))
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
        self.several = self.of_several(cx);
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
            .on_key_down(cx.listener(|this, event, _, cx| this.on_key(event, cx)))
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
            .map(|page| match self.chosen_bar(cx) {
                Some(bar) => page.child(bar),
                None => page.children(self.lifespan_notes(cx)),
            })
    }
}
