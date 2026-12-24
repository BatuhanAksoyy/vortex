//! What a tab says of its session at a glance, told by shape as well as
//! color: it waits for the user, works, or finished while out of sight.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, SharedString, TestSupportExt,
    assets::IconName as Lucide,
    component::{ActiveTheme as _, Icon, Sizable as _, tooltip::Tooltip},
    div,
};
use vortex_chat::ChatEvent;

use super::ChatPanel;

/// What the user has yet to see of the session.
#[derive(Default)]
pub(super) struct Unseen {
    /// Whether another tab of its group is shown over it.
    covered: bool,
    /// Its turn ended while covered.
    finished: bool,
}

impl Unseen {
    /// The dock shows the tab, or another over it.
    pub(super) fn show(&mut self, shown: bool) {
        self.covered = !shown;
        self.finished = false;
    }

    pub(super) fn follow(&mut self, event: &ChatEvent) {
        match event {
            ChatEvent::TurnStarted => self.finished = false,
            ChatEvent::TurnEnded { .. } => self.finished = self.covered,
            _ => {}
        }
    }
}

impl ChatPanel {
    /// Whether the agent can go on only once the user answers it.
    pub fn is_waiting(&self, cx: &App) -> bool {
        self.review.is_some() || self.chat.read(cx).remote_asking()
    }

    pub(super) fn mark(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let theme = cx.theme();
        let icon = |name| Icon::new(name).small();
        let (says, mark) = if self.is_waiting(cx) {
            let mark = icon(Lucide::CircleAlert).text_color(theme.warning);
            ("Waiting for you", mark.into_any_element())
        } else if self.is_working(cx) {
            let dot = div().size_1p5().rounded_full().bg(theme.primary);
            ("Working", dot.into_any_element())
        } else if self.unseen.finished {
            let mark = icon(Lucide::CircleCheck).text_color(theme.success);
            ("Finished", mark.into_any_element())
        } else {
            return None;
        };
        let mark = div()
            .id("chat-mark")
            .test_support()
            .aria_label(SharedString::from(says))
            .child(mark)
            .tooltip(move |window, cx| Tooltip::new(says).build(window, cx));
        Some(mark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_ended_out_of_sight_is_news_until_the_tab_is_shown() {
        let ended = ChatEvent::TurnEnded { completed: true };
        let mut unseen = Unseen::default();
        unseen.follow(&ended);
        assert!(!unseen.finished, "it ended in view");
        unseen.show(false);
        assert!(!unseen.finished, "it had been seen");
        unseen.follow(&ended);
        assert!(unseen.finished);
        unseen.show(true);
        assert!(!unseen.finished);
    }
}
