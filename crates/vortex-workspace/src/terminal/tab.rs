//! A terminal's tab: its number, what runs in it and how that stands.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, Pixels, SharedString, TestSupportExt,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Icon, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        tab::Tab,
    },
    div,
};
use vortex_chat::scale::ScaledButton as _;

use super::{TerminalPanel, TerminalTabs, tab_menu, work::Mark};

/// The agent's carry its mark. `shown` is for one of several side by side,
/// apart from the one the bar marks itself.
pub(super) fn tab(
    panel: &Entity<TerminalPanel>,
    width: Pixels,
    shown: bool,
    cx: &Context<TerminalTabs>,
) -> Tab {
    let read = panel.read(cx);
    let theme = cx.theme();
    let closed = panel.clone();
    let label: SharedString = format!("{} {}", read.number(), read.label()).into();
    let mark = read.work.mark(read.opener().is_some());
    let marks = h_flex()
        .pl_2()
        .gap_1()
        .children((read.opener()).map(|_| Icon::new(Lucide::Bot).small()))
        .children(mark.map(|mark| render_mark(mark, read.number(), cx)));
    let tip: SharedString = match read.work.said() {
        Some(said) => format!("{label}: {said}").into(),
        None => label.clone(),
    };
    Tab::new()
        .w(width)
        .when(shown, |tab| tab.bg(theme.tab_active.opacity(0.6)))
        .label(label.clone())
        .prefix(marks)
        .child(tab_menu::cover(panel, [label, tip], cx))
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

fn render_mark(mark: Mark, number: u32, cx: &Context<TerminalTabs>) -> AnyElement {
    let theme = cx.theme();
    let (icon, color, says) = match mark {
        Mark::Running => (Lucide::Circle, theme.primary, "Running"),
        Mark::Done => (Lucide::Check, theme.success, "Done"),
        Mark::Failed => (Lucide::CircleX, theme.danger, "Failed"),
    };
    div()
        .id(("terminal-mark", number))
        .test_support()
        .aria_label(says)
        .child(Icon::new(icon).xsmall().text_color(color))
        .into_any_element()
}
