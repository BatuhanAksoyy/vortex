//! A chat's project and name as its tab shows them. On the tab of the chat
//! the user is in, each is a button that changes it; on any other, a click
//! only goes to the chat.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, Focusable as _, MouseButton, MouseDownEvent, Pixels,
    SharedString, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, ElementExt as _, Icon, Sizable as _, h_flex, menu::ContextMenuExt as _,
        tooltip::Tooltip,
    },
    div, px,
};

use super::{ChatPanel, ChatPanelEvent, tab_menu};
use crate::harness_mark::harness_mark;

/// Tab titles past this many characters are cut, so a few tabs fit.
const TITLE_CHARS: usize = 28;

pub(crate) fn tab_title(title: Option<&str>) -> SharedString {
    let Some(title) = title else {
        return "New session".into();
    };
    if title.chars().count() <= TITLE_CHARS {
        return title.to_owned().into();
    }
    let cut: String = title.chars().take(TITLE_CHARS - 1).collect();
    format!("{}…", cut.trim_end()).into()
}

/// Where the tab stands, which decides what a click on its name does.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Front {
    /// Another chat is the one the user is in.
    #[default]
    No,
    Yes,
    /// In front already when the press on a part of the name came.
    Pressed,
}

/// What the mouse does with the tab.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Hold {
    #[default]
    No,
    /// It went down on the tab and has not come up since.
    Pressed,
    Dragged,
}

/// How a chat's tab stands among the others.
#[derive(Default)]
pub(super) struct Tab {
    /// Whether this is the chat the user is in.
    pub front: Front,
    pub among: Among,
    /// The same for every tab of its strip, so all of them fit while they
    /// can; `None` until they are laid out.
    pub width: Option<Pixels>,
    /// How wide the chat is, as is the strip of tabs over it.
    chat_width: Pixels,
    hold: Hold,
}

/// What a tab has in common with the others of its window.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Among {
    /// Whether it is the only tab, which then offers its own close button.
    pub alone: bool,
    /// Whether every tab is of the same project, which then goes unsaid
    /// where there is no room for it.
    pub one_project: bool,
    /// Whether the tabs run on more than one harness, which each then marks.
    pub several_harnesses: bool,
}

/// Narrower, a tab names only the conversation.
const NARROW: f32 = 180.;

/// Shrunk along with a long name beside it, a project's name of so few
/// characters would be nothing but dots.
const SHORT_PROJECT: usize = 12;

#[derive(Clone, Copy)]
enum Part {
    Project,
    Conversation,
}

impl ChatPanel {
    /// The harness its chat runs on.
    pub fn agent(&self, cx: &App) -> &'static str {
        self.chat.read(cx).agent_name()
    }

    pub fn set_among(&mut self, among: Among, cx: &mut Context<Self>) {
        if self.tab.among != among {
            self.tab.among = among;
            cx.notify();
        }
    }

    pub fn set_tab_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        if self.tab.width != Some(width) {
            self.tab.width = Some(width);
            cx.notify();
        }
    }

    /// Whether what is drawn is the tab at the pointer that drags it: a
    /// small box of its own, with room for one name.
    fn is_drag_image(&mut self, cx: &App) -> bool {
        // The drag is set aside while its image is drawn, and only then.
        let dragging = cx.has_active_drag();
        if dragging && self.tab.hold == Hold::Pressed {
            self.tab.hold = Hold::Dragged;
        }
        self.tab.hold == Hold::Dragged && !dragging
    }

    /// How wide the chat was drawn last.
    pub fn width(&self) -> Pixels {
        self.tab.chat_width
    }

    /// The chat's outermost element, which tells how wide it is.
    pub(super) fn measured(cx: &Context<Self>) -> Div {
        let view = cx.weak_entity();
        div().on_prepaint(move |bounds, _, cx| {
            let (view, width) = (view.clone(), bounds.size.width);
            // Later: a frame being drawn cannot ask for another.
            cx.defer(move |cx| {
                let _ = view.update(cx, |this, cx| this.fit(width, cx));
            });
        })
    }

    fn fit(&mut self, width: Pixels, cx: &mut Context<Self>) {
        if self.tab.chat_width != width {
            self.tab.chat_width = width;
            cx.emit(ChatPanelEvent::Resized);
        }
    }

    /// Whether this is the chat the user is in.
    pub fn set_front(&mut self, front: bool, cx: &mut Context<Self>) {
        if (self.tab.front != Front::No) != front {
            self.tab.front = if front { Front::Yes } else { Front::No };
            cx.notify();
        }
    }

    /// A press on a tab makes its chat the one the user is in, also where
    /// the tab is the shown one of another group, which the dock leaves be.
    pub(super) fn go_to(
        &mut self,
        _: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab.hold = Hold::Pressed;
        if self.tab.front == Front::No {
            cx.emit(ChatPanelEvent::Activated);
            self.chat.read(cx).focus_handle(cx).focus(window, cx);
        }
    }

    /// The tab: how the chat stands, its name, and what else marks it.
    pub(super) fn render_tab(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let running = self.is_working(cx);
        let terminals = self.has_terminals(cx);
        let (panel, chat) = (cx.entity().downgrade(), self.chat.clone());
        let image = self.is_drag_image(cx);
        let name = if image {
            let title = tab_title(self.chat.read(cx).title());
            div().min_w_0().truncate().child(title).into_any_element()
        } else {
            self.name(cx).into_any_element()
        };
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
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.tab.hold = Hold::No),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.tab.hold = Hold::No),
            )
            .gap_1p5()
            .when_some(self.tab.width, gpui_kit::Styled::w)
            .when(image, gpui_kit::Styled::max_w_full)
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

    fn is_narrow(&self) -> bool {
        self.tab.width.is_some_and(|width| width < px(NARROW))
    }

    /// The project, then the conversation.
    fn name(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let project = self.project.read(cx).name();
        let title = self.chat.read(cx).title().map(str::to_owned);
        let said = title.as_deref().unwrap_or("New session");
        let narrow = self.is_narrow();
        let front = self.tab.front != Front::No;
        let shows_project = !self.tab.among.one_project || (front && !narrow);
        h_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .gap_1p5()
            .when(shows_project, |name| {
                name.child(self.part(Part::Project, project.clone().into(), &project, cx))
                    .child("·")
            })
            .child(self.part(Part::Conversation, tab_title(title.as_deref()), said, cx))
    }

    fn part(
        &self,
        part: Part,
        shown: SharedString,
        said: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, other, label, tooltip) = match part {
            Part::Project => (
                "chat-project",
                "chat-tab-project",
                "Project",
                "Switch project",
            ),
            Part::Conversation => (
                "chat-title",
                "chat-tab-conversation",
                "Session",
                "Switch session",
            ),
        };
        // Tabs not in front have ids of their own, so each id names one.
        let front = self.tab.front != Front::No;
        let id: gpui_kit::ElementId = if front {
            id.into()
        } else {
            (other, cx.entity_id()).into()
        };
        let short = shown.chars().count() <= SHORT_PROJECT;
        let whole = matches!(part, Part::Project) && short && !self.is_narrow();
        let theme = cx.theme();
        div()
            .id(id)
            .test_support()
            .aria_label(SharedString::from(format!("{label}: {said}")))
            .flex()
            .min_w_0()
            .when(whole, gpui_kit::Styled::flex_none)
            .items_center()
            .gap_0p5()
            .px_0p5()
            .rounded(theme.radius)
            .child(div().min_w_0().truncate().child(shown))
            .child(chevron(front, cx))
            .when(front, |this| {
                this.hover(|style| style.bg(gpui_kit::black().opacity(0.08)))
                    .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
            })
            // The click that brings the chat to the front must not open
            // anything, so what the press found is what counts.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    if this.tab.front == Front::Yes {
                        this.tab.front = Front::Pressed;
                    }
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.tab.front == Front::Pressed {
                    this.tab.front = Front::Yes;
                    cx.stop_propagation();
                    Self::change(part, window, cx);
                }
            }))
            .into_any_element()
    }

    fn change(part: Part, window: &mut Window, cx: &mut Context<Self>) {
        match part {
            Part::Project => cx.emit(ChatPanelEvent::PickProject),
            // After the click is done with: the tab takes the focus on it.
            Part::Conversation => cx.defer_in(window, Self::open_picker),
        }
    }
}

/// Its room is kept on every tab: one that grew as it came to the front
/// would leave less of its name.
fn chevron(front: bool, cx: &gpui_kit::App) -> impl IntoElement + use<> {
    let icon = Icon::new(gpui_kit::assets::IconName::ChevronDown);
    let icon = icon.xsmall().text_color(cx.theme().muted_foreground);
    div()
        .flex_none()
        .when(!front, gpui_kit::Styled::invisible)
        .child(icon)
}

#[cfg(test)]
mod tests {
    use super::tab_title;

    #[test]
    fn long_titles_are_cut_to_fit_a_tab() {
        assert_eq!(tab_title(None), "New session");
        assert_eq!(tab_title(Some("Fix the build")), "Fix the build");
        let long = tab_title(Some("Replace the file tree with the session history"));
        assert!(long.chars().count() <= 28, "{long}");
        assert!(long.ends_with('…'));
    }
}
