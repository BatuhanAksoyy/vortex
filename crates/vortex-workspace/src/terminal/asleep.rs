//! A terminal before its shell starts: a session whose terminal was not used
//! yet, or one kept from the last start, with what it showed then.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, SharedString, TestSupportExt, Window,
    component::{ActiveTheme, button::Button, v_flex},
    div,
};
use jiff::{Timestamp, tz::TimeZone};
use serde::{Deserialize, Serialize};
use vortex_chat::scale::ScaledButton as _;

use super::{State, TerminalPanel, agent::type_once_ready};

/// What a terminal showed when Vortex was last open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Before {
    pub text: String,
    /// In seconds since 1970.
    pub at: i64,
    /// The command that was running, which does not start by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl Before {
    /// As it goes above the first line of the shell that takes over.
    pub(super) fn above(&self) -> String {
        let lines = self.text.replace('\n', "\r\n");
        format!("\x1b[2m{lines}\r\n── {} ──\x1b[0m\r\n", self.when())
    }

    fn when(&self) -> String {
        let zone = TimeZone::system();
        let at = Timestamp::from_second(self.at).unwrap_or_default();
        let (at, now) = (at.to_zoned(zone.clone()), Timestamp::now().to_zoned(zone));
        let day = if at.date() == now.date() {
            "Today".to_owned()
        } else if now.yesterday().is_ok_and(|day| day.date() == at.date()) {
            "Yesterday".to_owned()
        } else {
            at.strftime("%b %-d").to_string()
        };
        format!("{day} {}", at.strftime("%H:%M"))
    }
}

impl TerminalPanel {
    /// Whether it waits for a key to start its shell.
    pub(super) fn is_asleep(&self) -> bool {
        matches!(self.state, State::Asleep(_))
    }

    /// Starts the shell of one that shows nothing kept from before.
    pub(super) fn start_if_fresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.state, State::Asleep(None)) {
            self.start(window, cx);
        }
    }

    pub(super) fn sleep_after(&mut self, before: Option<Before>) {
        self.state = State::Asleep(before);
    }

    pub(super) fn render_asleep(&self, before: Option<&Before>, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let hint = "Press any key to start a shell.";
        let again = before.and_then(|before| before.command.clone());
        let again = again.map(|command| {
            let label = SharedString::from(format!("Run Again: {command}"));
            Button::new("terminal-run-again")
                .outline()
                .control()
                .label(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.run_again(command.clone(), window, cx);
                }))
        });
        let shown = before.map(|before| {
            // The end of it is what the user saw last.
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .justify_end()
                .overflow_hidden()
                .child(before.text.clone())
        });
        let line = before.map(|before| div().child(format!("── {} ──", before.when())));
        v_flex()
            .id("terminal-asleep")
            .test_support()
            .aria_label(hint)
            .size_full()
            .p_2()
            .gap_1()
            .font_family(self.grid.family())
            .text_size(self.grid.font_size())
            .text_color(theme.muted_foreground)
            .children(shown)
            .children(line)
            .child(div().font_family(theme.font_family.clone()).child(hint))
            .children(again)
            .into_any_element()
    }

    fn run_again(&mut self, command: String, window: &mut Window, cx: &mut Context<Self>) {
        self.start(window, cx);
        self.focus_content(window, cx);
        type_once_ready(&cx.entity(), command, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_shown_goes_above_faint_with_its_time() {
        let before = Before {
            text: "one\ntwo".into(),
            at: Timestamp::now().as_second(),
            command: None,
        };
        let above = before.above();
        assert!(
            above.starts_with("\x1b[2mone\r\ntwo\r\n── Today "),
            "{above:?}"
        );
        assert!(above.ends_with(" ──\x1b[0m\r\n"));
    }
}
