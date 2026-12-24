//! A chat's project and name as its tab shows them. On the tab of the chat
//! the user is in, each is a button that changes it; on any other, a click
//! only goes to the chat.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Focusable as _, MouseButton, MouseDownEvent, SharedString,
    TestSupportExt as _, Window,
    component::{ActiveTheme as _, Icon, Sizable as _, tooltip::Tooltip},
    div,
};

use super::{ChatPanel, ChatPanelEvent};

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

#[derive(Clone, Copy)]
enum Part {
    Project,
    Conversation,
}

impl ChatPanel {
    /// Whether this is the chat the user is in.
    pub fn set_front(&mut self, front: bool, cx: &mut Context<Self>) {
        if (self.front != Front::No) != front {
            self.front = if front { Front::Yes } else { Front::No };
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
        if self.front == Front::No {
            cx.emit(ChatPanelEvent::Activated);
            self.chat.read(cx).focus_handle(cx).focus(window, cx);
        }
    }

    /// The project, then the conversation.
    pub(super) fn name_parts(&self, cx: &mut Context<Self>) -> [AnyElement; 3] {
        let project = self.project.read(cx).name();
        let title = self.chat.read(cx).title().map(str::to_owned);
        let said = title.as_deref().unwrap_or("New conversation");
        [
            self.part(Part::Project, project.clone().into(), &project, cx),
            div().child("·").into_any_element(),
            self.part(Part::Conversation, tab_title(title.as_deref()), said, cx),
        ]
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
                "Conversation",
                "Switch conversation",
            ),
        };
        // Tabs not in front have ids of their own, so each id names one.
        let front = self.front != Front::No;
        let id: gpui_kit::ElementId = if front {
            id.into()
        } else {
            (other, cx.entity_id()).into()
        };
        let theme = cx.theme();
        // Its room is kept on every tab: one that grew as it came to the
        // front would put its close button where the next tab was.
        let chevron = Icon::new(gpui_kit::assets::IconName::ChevronDown)
            .xsmall()
            .text_color(theme.muted_foreground);
        div()
            .id(id)
            .test_support()
            .aria_label(SharedString::from(format!("{label}: {said}")))
            .flex()
            .items_center()
            .gap_0p5()
            .px_0p5()
            .rounded(theme.radius)
            .child(shown)
            .child(
                div()
                    .when(!front, gpui_kit::Styled::invisible)
                    .child(chevron),
            )
            .when(front, |this| {
                this.hover(|style| style.bg(gpui_kit::black().opacity(0.08)))
                    .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
            })
            // The click that brings the chat to the front must not open
            // anything, so what the press found is what counts.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    if this.front == Front::Yes {
                        this.front = Front::Pressed;
                    }
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.front == Front::Pressed {
                    this.front = Front::Yes;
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
