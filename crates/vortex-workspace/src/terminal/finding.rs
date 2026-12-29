//! Looking for words in a terminal and what scrolled away.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, KeyDownEvent, SharedString, Subscription, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Disableable as _, IconName,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
    },
    div, px,
};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};
use vortex_terminal::{Found, Stretch, Terminal};

use super::TerminalPanel;
use crate::bar_commands::Room;

const INPUT_WIDTH: f32 = 200.;
/// The count of what was found shows from the first width on, and the
/// buttons that step through it from the second. The box to type in goes
/// before both, and Enter and Shift+Enter step too.
const COUNT_REMS: f32 = 24.;
const STEPS_REMS: f32 = 15.;

pub(super) struct Finding {
    words: Entity<InputState>,
    /// Oldest first.
    found: Vec<Found>,
    /// Which of them is shown, counted from the newest, whose place among
    /// all stays as more output comes.
    back: usize,
    room: Room,
    _typed: Subscription,
}

impl Finding {
    fn shown(&self) -> Option<&Found> {
        let at = self.found.len().checked_sub(self.back + 1)?;
        self.found.get(at)
    }
}

impl TerminalPanel {
    /// Opens the box to type in, on what is selected; once open, puts the
    /// cursor back in it.
    pub(super) fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal() else {
            return;
        };
        let selected = terminal.selection().filter(|text| !text.contains('\n'));
        if self.finding.is_none() {
            let words = cx.new(|cx| InputState::new(window, cx).placeholder("Find"));
            let typed = cx.subscribe(&words, |this, _, event, cx| match event {
                InputEvent::Change => this.look_for_words(cx),
                InputEvent::PressEnter { shift: true, .. } => this.step_found(-1, cx),
                InputEvent::PressEnter { .. } => this.step_found(1, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            });
            self.finding = Some(Finding {
                words,
                found: Vec::new(),
                back: 0,
                room: Room::default(),
                _typed: typed,
            });
        }
        let Some(finding) = &self.finding else {
            return;
        };
        finding.words.clone().update(cx, |words, cx| {
            if let Some(selected) = selected {
                words.set_value(selected, window, cx);
            }
            words.focus(window, cx);
        });
        self.look_for_words(cx);
    }

    pub(super) fn stop_finding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn look_for_words(&mut self, cx: &mut Context<Self>) {
        let words = self.finding.as_ref().map(|it| it.words.read(cx).value());
        let words = words.unwrap_or_default();
        let found = self.terminal().map(|terminal| terminal.find(&words));
        if let Some(finding) = &mut self.finding {
            finding.found = found.unwrap_or_default();
            finding.back = 0;
        }
        self.show_found(cx);
    }

    /// New output moved what was found, and may hold more.
    pub(super) fn find_again(&mut self, cx: &gpui_kit::App) {
        let Some(finding) = &self.finding else {
            return;
        };
        let words = finding.words.read(cx).value();
        let found = self.terminal().map(|terminal| terminal.find(&words));
        if let Some(finding) = &mut self.finding {
            let found = found.unwrap_or_default();
            let more = found.len().saturating_sub(finding.found.len());
            finding.back = (finding.back + more).min(found.len().saturating_sub(1));
            finding.found = found;
        }
    }

    /// Goes `by` places towards the oldest, around the end.
    fn step_found(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(finding) = &mut self.finding
            && let Ok(count) = isize::try_from(finding.found.len())
            && count > 0
        {
            let back = isize::try_from(finding.back).unwrap_or_default();
            finding.back = (back + by).rem_euclid(count).unsigned_abs();
        }
        self.show_found(cx);
    }

    fn show_found(&self, cx: &mut Context<Self>) {
        let shown = self.finding.as_ref().and_then(Finding::shown);
        if let (Some(terminal), Some(found)) = (self.terminal(), shown) {
            terminal.show(found);
        }
        cx.notify();
    }

    pub(super) fn found_in_sight(&self, terminal: &Terminal) -> Vec<Stretch> {
        let finding = self.finding.as_ref();
        finding.map_or_else(Vec::new, |finding| terminal.in_sight(&finding.found))
    }

    pub(super) fn render_finding(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let finding = self.finding.as_ref()?;
        let theme = cx.theme();
        let said = SharedString::from(finding.said(cx));
        let bar = h_flex()
            .id("terminal-find")
            .test_support()
            .relative()
            .child(finding.room.measure(cx.entity_id()))
            .flex_none()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.stop_finding(window, cx);
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(px(INPUT_WIDTH))
                    .child(Input::new(&finding.words).aria_label("Find in the terminal")),
            )
            .children((!finding.room.under(COUNT_REMS, cx)).then(|| {
                div()
                    .id("terminal-found")
                    .test_support()
                    .aria_label(said.clone())
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(said)
            }))
            .child(div().ml_auto())
            .when(!finding.room.under(STEPS_REMS, cx), |bar| {
                bar.child(finding.step(1, cx)).child(finding.step(-1, cx))
            })
            .child(
                Button::new("terminal-find-close")
                    .ghost()
                    .control_icon(IconName::Close)
                    .tooltip("Close (Escape)")
                    .on_click(cx.listener(|this, _, window, cx| this.stop_finding(window, cx))),
            );
        Some(bar)
    }
}

impl Finding {
    /// Which of how many is shown.
    fn said(&self, cx: &App) -> String {
        match self.found.len() {
            0 if self.words.read(cx).value().is_empty() => String::new(),
            0 => "No results".to_owned(),
            count => format!("{} of {count}", count - self.back),
        }
    }

    fn step(&self, by: isize, cx: &Context<TerminalPanel>) -> Button {
        let (id, icon, tip) = if by > 0 {
            ("terminal-find-older", Lucide::ArrowUp, "Older (Enter)")
        } else {
            (
                "terminal-find-newer",
                Lucide::ArrowDown,
                "Newer (Shift+Enter)",
            )
        };
        Button::new(id)
            .ghost()
            .control_icon(icon)
            .tooltip(tip)
            .disabled(self.found.is_empty())
            .on_click(cx.listener(move |this, _, _, cx| this.step_found(by, cx)))
    }
}
