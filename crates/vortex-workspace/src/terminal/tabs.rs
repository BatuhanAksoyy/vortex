//! A session's terminals, in tabs: the user's and those the chat's agent
//! opened, which say so.

use std::path::PathBuf;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, EventEmitter, SharedString, Subscription, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Icon, IconName, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
        h_flex,
        tab::{Tab, TabBar},
        tooltip::Tooltip,
        v_flex,
    },
    div, px,
};
use vortex_chat::{ChatView, scale::ScaledButton as _};

use super::{ShellExited, TerminalPanel, moving, tab_menu};
use crate::chat_panel::tab_title;

/// Every tab is this wide, so a long command does not crowd the others out.
const TAB_WIDTH: f32 = 160.;
/// The session's name stops here, leaving the tabs room.
const SESSION_WIDTH: f32 = 180.;

pub enum TerminalTabsEvent {
    Close,
    /// The last tab closed.
    Emptied,
}

pub struct TerminalTabs {
    folder: Option<PathBuf>,
    pub(super) tabs: Vec<Entity<TerminalPanel>>,
    pub(super) active: usize,
    /// The tab shown to the active one's right, while the panel is split.
    /// Held as the tab, not its place, which closing another tab moves.
    pub(super) beside: Option<Entity<TerminalPanel>>,
    /// The number the next tab gets. Numbers are not reused while a tab is
    /// open, so one the agent kept does not come to name another tab; with
    /// every tab closed, counting starts again.
    pub(super) next: u32,
    /// The harness the chat's agent runs on, as its tabs name it.
    pub(super) agent: &'static str,
    /// Whether the agent ran, typed or closed something the user has not
    /// looked at since.
    pub(super) unseen: bool,
    /// The session these terminals belong to, named in the tab bar since the
    /// panel changes with the active chat.
    session: Option<(Entity<ChatView>, Subscription)>,
}

impl EventEmitter<TerminalTabsEvent> for TerminalTabs {}

impl TerminalTabs {
    /// Tabs whose shells start in `folder`; without one, they run none.
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            tabs: Vec::new(),
            active: 0,
            beside: None,
            next: 1,
            agent: "The agent",
            unseen: false,
            session: None,
        }
    }

    /// Names `chat`, whose title may change, as the session these belong to.
    pub fn belong_to(&mut self, chat: &Entity<ChatView>, cx: &mut Context<Self>) {
        let watch = cx.observe(chat, |_, _, cx| cx.notify());
        self.session = Some((chat.clone(), watch));
    }

    pub fn count(&self) -> usize {
        self.tabs.len()
    }

    /// How many run a program that closing them would end.
    pub fn busy(&self, cx: &App) -> usize {
        let busy = self.tabs.iter().filter(|tab| tab.read(cx).is_busy());
        busy.count()
    }

    pub fn is_unseen(&self) -> bool {
        self.unseen
    }

    /// The user sees the terminals now.
    pub fn seen(&mut self) {
        self.unseen = false;
    }

    /// The user sees the tabs now; with none, a shell starts.
    pub fn shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.seen();
        if self.tabs.is_empty() {
            self.open(None, window, cx);
        }
    }

    /// Names the harness the chat's agent runs on, such as `Codex`.
    pub fn set_agent(&mut self, title: &'static str) {
        self.agent = title;
    }

    /// Opens a tab and shows it; `opener` names the agent that opened it.
    pub fn open(
        &mut self,
        opener: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TerminalPanel> {
        let number = self.next;
        self.next += 1;
        let folder = self.folder.clone();
        let panel = cx.new(|cx| TerminalPanel::new(folder.as_deref(), number, opener, window, cx));
        let exited = cx.subscribe_in(
            &panel,
            window,
            |this, panel, _: &ShellExited, window, cx| {
                this.remove(panel, window, cx);
            },
        );
        exited.detach();
        self.tabs.push(panel.clone());
        self.active = self.tabs.len() - 1;
        cx.notify();
        panel
    }

    pub(super) fn tabs(&self) -> &[Entity<TerminalPanel>] {
        &self.tabs
    }

    pub(super) fn find(&self, number: u32, cx: &Context<Self>) -> Option<Entity<TerminalPanel>> {
        let mut tabs = self.tabs.iter();
        tabs.find(|panel| panel.read(cx).number() == number)
            .cloned()
    }

    /// Closes the tab, which ends its shell.
    pub(super) fn remove(
        &mut self,
        panel: &Entity<TerminalPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|tab| tab == panel) else {
            return;
        };
        let focused = panel.read(cx).focus.contains_focused(window, cx);
        self.tabs.remove(index);
        if index < self.active || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.unsplit_if_alone();
        if self.tabs.is_empty() {
            self.next = 1;
            cx.emit(TerminalTabsEvent::Emptied);
        } else if focused {
            self.focus_content(window, cx);
        }
        cx.notify();
    }

    /// Closes the tab the user asked to, asking first when a program still
    /// runs in it. The shell ending on its own and the agent closing a tab
    /// go through [`Self::remove`] and are not asked.
    pub(super) fn close(
        &mut self,
        panel: &Entity<TerminalPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_all(vec![panel.clone()], window, cx);
    }

    /// Closes every tab but `keep`, which stays, so the panel does not close.
    pub(super) fn remove_others(
        &mut self,
        keep: &Entity<TerminalPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let others = self.tabs.iter().filter(|tab| *tab != keep).cloned();
        self.close_all(others.collect(), window, cx);
    }

    fn close_all(
        &mut self,
        panels: Vec<Entity<TerminalPanel>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if panels.iter().any(|panel| panel.read(cx).is_busy()) {
            ask_to_end(panels, window, cx);
            return;
        }
        self.remove_all(&panels, window, cx);
    }

    fn remove_all(
        &mut self,
        panels: &[Entity<TerminalPanel>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for panel in panels {
            self.remove(panel, window, cx);
        }
    }

    pub(super) fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let index = index.min(self.tabs.len().saturating_sub(1));
        // Picking the tab on the right swaps the two, so both stay in view.
        if self.beside.as_ref() == self.tabs.get(index) {
            self.beside = self.tabs.get(self.active).cloned();
        }
        self.active = index;
        self.unsplit_if_alone();
        self.focus_content(window, cx);
        cx.notify();
    }

    pub(super) fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open(None, window, cx);
        self.focus_content(window, cx);
    }

    pub fn focus_content(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.tabs.get(self.active) {
            panel.update(cx, |panel, cx| panel.focus_content(window, cx));
        }
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> TabBar {
        let tabs: Vec<Tab> = self.tabs.iter().map(|panel| tab(panel, cx)).collect();
        let new = Button::new("terminal-new")
            .ghost()
            .control_icon(Lucide::Plus)
            .tooltip("New Terminal")
            .on_click(cx.listener(|this, _, window, cx| this.new_tab(window, cx)));
        let split = Button::new("terminal-split")
            .ghost()
            .control_icon(Lucide::Columns2)
            .tooltip("Split Terminal")
            .on_click(cx.listener(|this, _, window, cx| this.split(window, cx)));
        let close = Button::new("terminal-close")
            .ghost()
            .control_icon(IconName::Close)
            .tooltip("Close Panel")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(TerminalTabsEvent::Close)));
        // Plain caption in the bar's end, not among the tabs: it is not
        // something to click.
        let session = self.session.as_ref().map(|(chat, _)| {
            let title = tab_title(chat.read(cx).title());
            let caption: SharedString = format!("Session: {title}").into();
            div()
                .id("terminal-session")
                .test_support()
                .min_w_0()
                .max_w(px(SESSION_WIDTH))
                .truncate()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(caption.clone())
                .tooltip(move |window, cx| Tooltip::new(caption.clone()).build(window, cx))
        });
        TabBar::new("terminal-tabs")
            .max_width(px(TAB_WIDTH))
            .selected_index(self.active)
            .on_click(cx.listener(|this, index: &usize, window, cx| {
                this.activate(*index, window, cx);
            }))
            .children(tabs)
            .suffix(
                h_flex()
                    .px_2()
                    .gap_2()
                    .items_center()
                    .children(session)
                    .child(h_flex().gap_1().child(new).child(split).child(close)),
            )
    }
}

fn ask_to_end(
    panels: Vec<Entity<TerminalPanel>>,
    window: &mut Window,
    cx: &mut Context<TerminalTabs>,
) {
    let tabs = cx.entity().downgrade();
    let (title, description) = if let [panel] = panels.as_slice() {
        (
            format!("Close terminal {}?", panel.read(cx).number()),
            "A program is still running in it. Closing the terminal ends it.",
        )
    } else {
        (
            format!("Close {} terminals?", panels.len()),
            "A program is still running in one of them. Closing the terminals ends it.",
        )
    };
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (tabs, panels) = (tabs.clone(), panels.clone());
        let footer = DialogFooter::new()
            .child(
                Button::new("keep-terminals")
                    .label("Cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                Button::new("end-terminals")
                    .danger()
                    .label("Close Terminal")
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        let _ = tabs.update(cx, |tabs, cx| tabs.remove_all(&panels, window, cx));
                    }),
            );
        alert
            .title(title.clone())
            .description(description)
            .footer(footer)
    });
}

/// A tab; the agent's carry its mark and run its command as their label.
fn tab(panel: &Entity<TerminalPanel>, cx: &Context<TerminalTabs>) -> Tab {
    let read = panel.read(cx);
    let closed = panel.clone();
    let label: SharedString = format!("{} {}", read.number(), read.label()).into();
    let mark = read
        .opener()
        .map(|_| div().pl_2().child(Icon::new(Lucide::Bot).small()));
    let tip = label.clone();
    Tab::new()
        .w(px(TAB_WIDTH))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .label(label.clone())
        .when_some(mark, Tab::prefix)
        .child(tab_menu::cover(panel, read.number(), label, cx))
        .suffix(
            Button::new(("terminal-close-tab", read.number()))
                .ghost()
                .row_icon(IconName::Close)
                .tooltip("Close Terminal")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.close(&closed, window, cx);
                })),
        )
}

impl Render for TerminalTabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab_bar = self.tab_bar(cx);
        let theme = cx.theme();
        let content = self.render_split(cx);
        let root = v_flex().id("terminal");
        moving::landing(root, cx)
            .test_support()
            .aria_label("Terminal")
            .size_full()
            .bg(theme.background)
            .child(tab_bar)
            .child(div().flex_1().min_h_0().children(content))
    }
}
