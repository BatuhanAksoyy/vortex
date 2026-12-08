//! Two of a session's shells side by side.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, TestSupportExt, Window,
    component::{
        ActiveTheme,
        resizable::{h_resizable, resizable_panel},
    },
    div,
};

use super::{TerminalPanel, TerminalTabs};

impl TerminalTabs {
    /// Opens a shell to the right of the active one.
    pub(super) fn split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let left = self.active;
        let panel = self.open(None, window, cx);
        self.active = left;
        self.beside = Some(panel.clone());
        panel.update(cx, |panel, cx| panel.focus_content(window, cx));
        cx.notify();
    }

    /// The tab on the right, while there is one apart from the active tab.
    pub(super) fn shown_beside(&self) -> Option<&Entity<TerminalPanel>> {
        let active = self.tabs.get(self.active);
        self.beside
            .as_ref()
            .filter(|beside| Some(*beside) != active)
    }

    pub(super) fn unsplit_if_alone(&mut self) {
        let kept = (self.beside.as_ref()).is_some_and(|beside| self.tabs.contains(beside));
        if !kept || self.shown_beside().is_none() {
            self.beside = None;
        }
    }

    /// The active shell, with the one beside it while split.
    pub(super) fn render_split(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme();
        let active = self.tabs.get(self.active).cloned();
        match (active, self.shown_beside().cloned()) {
            (Some(left), Some(right)) => Some(
                h_resizable("terminal-split")
                    .child(resizable_panel().child(left))
                    .child(
                        resizable_panel().child(
                            div()
                                .id("terminal-beside")
                                .test_support()
                                .size_full()
                                .border_l_1()
                                .border_color(theme.border)
                                .child(right),
                        ),
                    )
                    .into_any_element(),
            ),
            (left, _) => left.map(IntoElement::into_any_element),
        }
    }
}
