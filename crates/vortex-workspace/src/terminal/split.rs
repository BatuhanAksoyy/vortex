//! A session's shells side by side.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, TestSupportExt, Window,
    component::{
        ActiveTheme,
        resizable::{h_resizable, resizable_panel},
    },
    div, px,
};

use super::{TerminalPanel, TerminalTabs};

/// Narrower, a shell's lines break everywhere.
const LEAST_WIDTH: f32 = 160.;

impl TerminalTabs {
    /// Whether there is room for one more beside those shown.
    pub(super) fn can_split(&self) -> bool {
        let more = f32::from(u16::try_from(self.shown.len() + 1).unwrap_or(u16::MAX));
        // Not laid out yet, it has no width.
        self.width == px(0.) || self.width / more >= px(LEAST_WIDTH)
    }

    /// Opens a shell to the right of the active one.
    pub(super) fn split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_split() {
            return;
        }
        let shown = self.shown.clone();
        let beside = self.tabs.get(self.active).cloned();
        let panel = self.open(None, window, cx);
        self.shown = shown;
        let at = beside.and_then(|it| self.shown.iter().position(|shown| *shown == it));
        let at = at.map_or(self.shown.len(), |at| at + 1);
        self.shown.insert(at, panel.clone());
        panel.update(cx, |panel, cx| panel.focus_content(window, cx));
        cx.notify();
    }

    /// Shows the active tab: where it is if it is shown, else in the place
    /// of the tab `before` that was active.
    pub(super) fn show_active(&mut self, before: Option<&Entity<TerminalPanel>>) {
        self.shown.retain(|shown| self.tabs.contains(shown));
        let Some(active) = self.tabs.get(self.active).cloned() else {
            return;
        };
        if self.shown.contains(&active) {
            return;
        }
        let place = before.and_then(|it| self.shown.iter().position(|shown| shown == it));
        match place.or_else(|| self.shown.len().checked_sub(1)) {
            Some(at) => self.shown[at] = active,
            None => self.shown.push(active),
        }
    }

    /// The user went to `panel`, one of those shown.
    pub(super) fn went_to(&mut self, panel: &Entity<TerminalPanel>, cx: &mut Context<Self>) {
        let at = self.tabs.iter().position(|tab| tab == panel);
        if let Some(at) = at.filter(|at| *at != self.active)
            && self.shown.contains(panel)
        {
            self.active = at;
            self.reveal_active();
            cx.notify();
        }
    }

    /// The shells shown, side by side.
    pub(super) fn render_split(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if let [alone] = self.shown.as_slice() {
            return Some(alone.clone().into_any_element());
        }
        let border = cx.theme().border;
        let panels = self.shown.iter().enumerate().map(|(at, shown)| {
            resizable_panel().child(
                div()
                    .id(("terminal-beside", at))
                    .test_support()
                    .size_full()
                    .when(at > 0, |beside| beside.border_l_1().border_color(border))
                    .child(shown.clone()),
            )
        });
        // With another count, all share the width anew.
        let split = h_resizable(("terminal-split", self.shown.len()));
        (!self.shown.is_empty()).then(|| split.children(panels).into_any_element())
    }
}
