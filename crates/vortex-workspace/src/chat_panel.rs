//! A chat as a tab in the dock. Each one runs its own agent process, which
//! keeps working while another tab is shown.

mod commit;
mod event;
mod mark;
mod phone;
mod pickers;
mod settings;
mod tab_actions;
mod terminal_under;
mod title;
mod turn_commit;
mod work_strip;
mod worktree;

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, MouseButton, Pixels, SharedString,
    Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        dock::{BasePanel, Panel, PanelEvent},
        h_flex,
        menu::{ContextMenuExt as _, PopupMenu},
        tooltip::Tooltip,
        v_flex,
    },
    div,
};
use vortex_chat::{ChatEvent, ChatView, SignIn, Status, scale::ScaledButton as _};

mod tab_menu;

pub use event::ChatPanelEvent;
pub(crate) use mark::Mark;
pub(crate) use title::{Among, tab_title};
pub use turn_commit::others::Uncommitted;

use crate::{
    commit_review::CommitReview, conversation_picker::ConversationPicker,
    harness_mark::harness_mark, project::Project, project_picker::ProjectPicker,
    terminal::TerminalTabs,
};

pub struct ChatPanel {
    chat: Entity<ChatView>,
    project: Entity<Project>,
    /// The conversations page over the chat, while open.
    picker: Option<(Entity<ConversationPicker>, Subscription)>,
    /// The projects page over the chat, while open.
    projects: Option<(Entity<ProjectPicker>, Subscription)>,
    /// A commit the agent asked for, while it waits for the user.
    review: Option<(Entity<CommitReview>, Subscription)>,
    turn: turn_commit::TurnWatch,
    /// It goes on in another window, so its tab closing ends nothing.
    moving: bool,
    /// Vortex committed for this chat, so it may push as the chat ends.
    made_commit: bool,
    worktree: worktree::WorktreeState,
    /// The settings chosen for this chat alone, over its project's.
    session: serde_json::Value,
    unseen: mark::Unseen,
    /// How its tab stands among the others.
    tab: title::Tab,
    /// The dock tracks the active panel's handle on the group around it, so
    /// it must not be the chat's own, which the composer tracks too: one
    /// focus reported by two elements panics GPUI's accessibility tree.
    focus: FocusHandle,
    /// The session's terminals, which its tab marks while any is open.
    terminals: Option<(Entity<TerminalTabs>, Subscription)>,
    /// The terminals drawn under the chat, and how tall they start, while
    /// split chats each have their own.
    terminal_under: Option<(Entity<TerminalTabs>, Pixels)>,
    _subscriptions: Vec<Subscription>,
}

impl ChatPanel {
    pub fn new(
        chat: Entity<ChatView>,
        project: Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let subscriptions = vec![
            // The tab title and its running mark come from the chat.
            cx.observe(&chat, |_, _, cx| cx.notify()),
            cx.subscribe_in(&chat, window, |this, _, event: &ChatEvent, window, cx| {
                this.unseen.follow(event);
                this.follow_turn(event, window, cx);
            }),
            cx.on_focus_in(&focus, window, |_, _, cx| {
                cx.emit(ChatPanelEvent::Activated);
            }),
            // The dock focuses the panel when its tab is chosen.
            cx.on_focus(&focus, window, |this, window, cx| {
                this.keyboard(cx).focus(window, cx);
            }),
        ];
        let mut this = Self {
            chat,
            project,
            picker: None,
            review: None,
            turn: turn_commit::TurnWatch::default(),
            moving: false,
            made_commit: false,
            worktree: worktree::WorktreeState::default(),
            session: serde_json::Value::Object(serde_json::Map::new()),
            projects: None,
            unseen: mark::Unseen::default(),
            tab: title::Tab::default(),
            focus,
            terminals: None,
            terminal_under: None,
            _subscriptions: subscriptions,
        };
        this.watch_unsaved(cx);
        this.read_worktree(cx);
        this.settings_changed(cx);
        this.follow_repo(cx);
        this
    }

    fn watch_unsaved(&self, cx: &mut Context<Self>) {
        let panel = cx.entity().downgrade();
        let unsaved = move |cx: &App| {
            let Some(panel) = panel.upgrade() else {
                return Vec::new();
            };
            let files = panel.read(cx).project.read(cx).unsaved(cx).into_iter();
            files
                .map(|document| document.read(cx).title().clone())
                .collect()
        };
        self.chat
            .update(cx, |chat, _| chat.watch_unsaved(Rc::new(unsaved)));
    }

    /// Marks the tab while `tabs` hold a terminal.
    pub fn mark_terminals(&mut self, tabs: &Entity<TerminalTabs>, cx: &mut Context<Self>) {
        let watch = cx.observe(tabs, |_, _, cx| cx.notify());
        self.terminals = Some((tabs.clone(), watch));
    }

    pub fn chat(&self) -> &Entity<ChatView> {
        &self.chat
    }

    /// The project the chat works in.
    pub fn project(&self) -> &Entity<Project> {
        &self.project
    }

    /// Works in `project` from now on, with a new conversation on
    /// `sign_in`; `None` keeps the one in use.
    pub fn move_to(
        &mut self,
        project: Entity<Project>,
        sign_in: Option<&SignIn>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project != project {
            let root = project.read(cx).root().to_owned();
            self.project = project;
            self.chat
                .update(cx, |chat, cx| chat.move_to(root, sign_in, window, cx));
            self.read_worktree(cx);
            self.settings_changed(cx);
            self.follow_repo(cx);
        }
    }
}

impl EventEmitter<PanelEvent> for ChatPanel {}
impl EventEmitter<ChatPanelEvent> for ChatPanel {}

impl BasePanel for ChatPanel {
    fn panel_name(&self) -> &'static str {
        "ChatPanel"
    }

    /// Not by the dock while a turn runs or a terminal is open, which it
    /// would end unasked.
    fn closable(&self, cx: &App) -> bool {
        !self.is_working(cx) && !self.has_terminals(cx)
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.unseen.show(active);
        if active {
            // Once the dock is done: a layout being laid out shows each tab.
            cx.defer_in(window, Self::wake_shown);
        }
        cx.notify();
    }

    fn on_removed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.moving {
            cx.emit(ChatPanelEvent::Removed);
            return;
        }
        let push = self.settings(cx).git.push;
        if let Some(push) = (self.made_commit)
            .then(|| crate::pushing::wanted(vortex_settings::PushPolicy::SessionEnd, &push))
            .flatten()
        {
            let project = self.project.read(cx).root().to_path_buf();
            crate::pushing::push_in_background(project, push, window, cx);
        }
        self.drop_unused_worktree(window, cx);
        cx.emit(ChatPanelEvent::Removed);
    }
}

impl Panel for ChatPanel {
    /// The project and conversation after the session's mark, and the close
    /// button where the dock draws none.
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.is_working(cx);
        let terminals = self.has_terminals(cx);
        let (panel, chat) = (cx.entity().downgrade(), self.chat.clone());
        let name = self.name(cx);
        let several = self.tab.among.several_harnesses;
        let harness = several.then(|| harness_mark("chat-tab-harness", self.agent(cx), cx));
        h_flex()
            .id("chat-tab-title")
            .test_support()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::go_to))
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|_, _, _, cx| cx.emit(ChatPanelEvent::Close)),
            )
            .gap_1p5()
            .when_some(self.tab.width, gpui_kit::Styled::w)
            .children(self.mark(cx))
            .children(harness)
            .child(name)
            .children(self.worktree_mark())
            .when(terminals, |this| {
                this.child(
                    div()
                        .id("chat-terminal-mark")
                        .test_support()
                        .child(Icon::new(gpui_kit::assets::IconName::SquareTerminal).small())
                        .tooltip(|window, cx| Tooltip::new("Has terminals").build(window, cx)),
                )
            })
            .when(self.tab.among.alone || running || terminals, |this| {
                this.child(Self::close_button(cx))
            })
            .context_menu(move |menu, window, cx| tab_menu::build(menu, &panel, &chat, window, cx))
    }

    /// None, so the tab draws [`Panel::title`], which holds the close button.
    fn tab_name(&self, _: &App) -> Option<SharedString> {
        None
    }

    /// Drawn here rather than as toolbar buttons, which the dock shrinks to
    /// a size where the icons blur on a standard-density display.
    fn title_suffix(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        self.tab_actions(cx)
    }

    /// The buttons of a narrow chat's bar go here, in the one menu.
    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        Self::in_menu(menu, cx)
    }

    /// The chat draws its own margins.
    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl ChatPanel {
    /// Starts a reopened chat's process once its tab is the one shown.
    fn wake_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.unseen.is_shown() {
            self.chat.update(cx, |chat, cx| chat.shown(window, cx));
        }
    }

    /// The session goes on in another window once its tab here is closed.
    pub fn set_moving(&mut self) {
        self.moving = true;
    }

    pub fn is_moving(&self) -> bool {
        self.moving
    }

    /// Whether its tab is the one shown of its group.
    pub fn is_shown(&self) -> bool {
        self.unseen.is_shown()
    }

    /// Whether a turn runs, which ends with the tab.
    pub fn is_working(&self, cx: &App) -> bool {
        self.chat.read(cx).status() == Status::Running
    }

    fn has_terminals(&self, cx: &App) -> bool {
        let terminals = self.terminals.as_ref();
        terminals.is_some_and(|(tabs, _)| tabs.read(cx).at_work(cx))
    }

    /// The programs its terminals run, which end with the tab.
    pub fn programs(&self, cx: &App) -> usize {
        let terminals = self.terminals.as_ref();
        terminals.map_or(0, |(tabs, _)| tabs.read(cx).busy(cx))
    }

    fn close_button(cx: &Context<Self>) -> Button {
        Button::new("chat-close")
            .ghost()
            .row_icon(Icon::new(gpui_kit::assets::IconName::Close))
            .tab_stop(false)
            .tooltip("Close session")
            .on_click(cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(ChatPanelEvent::Close);
            }))
    }
}

impl Focusable for ChatPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ChatPanel {
    /// A click anywhere in the chat makes it the one a new chat goes
    /// beside, also on text or buttons that take no focus. The dock also
    /// shows each group's tab when it lays them out, which says nothing of
    /// where the user works, so being shown does not.
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The backdrop keeps clicks from reaching the chat under it.
        let picker = self.picker.as_ref().map(|(picker, _)| {
            div()
                .id("conversations-overlay")
                .test_support()
                .absolute()
                .inset_0()
                .p_3()
                .occlude()
                .bg(cx.theme().overlay)
                .child(picker.clone())
        });
        let projects = self.projects.as_ref().map(|(page, _)| {
            v_flex()
                .id("projects-overlay")
                .test_support()
                .absolute()
                .inset_0()
                .p_3()
                .items_center()
                .occlude()
                .bg(cx.theme().overlay)
                .child(page.clone())
        });
        let review = self.review.as_ref().map(|(review, _)| {
            v_flex()
                .absolute()
                .inset_0()
                .p_4()
                .items_center()
                .justify_end()
                .occlude()
                .bg(cx.theme().overlay)
                .child(review.clone())
        });
        Self::measured(cx)
            .relative()
            .size_full()
            .capture_any_mouse_down(cx.listener(|_, _, _, cx| cx.emit(ChatPanelEvent::Activated)))
            .child(
                v_flex()
                    .size_full()
                    .children(self.render_worktree(cx))
                    .children(self.render_work(cx))
                    .child(Self::under_pages(cx).child(self.render_chat(cx))),
            )
            .children(review)
            .children(picker)
            .children(projects)
    }
}
