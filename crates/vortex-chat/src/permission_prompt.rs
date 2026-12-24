//! The permission question shown at the composer while the agent waits:
//! numbered options answered by click, number key or arrows + Enter, and a
//! field to tell the agent what to do instead.

mod detail;
mod wording;

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent,
    SharedString, Subscription, TestSupportExt, WeakEntity, Window,
    component::{
        ActiveTheme, h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
};
use vortex_agent::{Decision, PermissionRequest, Remember, RuleScope};

use crate::{chat_view::ChatView, scale::ScaledText as _, spinner};
use detail::Detail;
pub(crate) use wording::{change_lines, describe};

/// What the user does at a card that asks.
pub enum CardEvent {
    Answered(Decision),
    /// The start of a message, typed while the card has the keyboard.
    Typed(String),
}

/// Who asks, and where.
pub struct Asker<'a> {
    pub root: &'a Path,
    pub agent: &'a str,
    pub chat: WeakEntity<ChatView>,
}

type PromptOption = (&'static str, &'static str, Decision);

pub struct PermissionPrompt {
    request: PermissionRequest,
    title: String,
    detail: Detail,
    /// The chat it asks in, which opens the files a plan links to.
    chat: WeakEntity<ChatView>,
    selected: usize,
    feedback: gpui_kit::Entity<InputState>,
    focus: FocusHandle,
    _subscription: Subscription,
}

impl EventEmitter<CardEvent> for PermissionPrompt {}

impl PermissionPrompt {
    pub fn new(
        request: PermissionRequest,
        asker: Asker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Asker { root, agent, chat } = asker;
        let instead = format!("Tell {agent} what to do instead");
        let feedback = cx.new(|cx| InputState::new(window, cx).placeholder(instead));
        let subscription = cx.subscribe_in(&feedback, window, |_, input, event, _, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let text = input.read(cx).value().trim().to_owned();
                let feedback = (!text.is_empty()).then_some(text);
                Self::answer(Decision::Deny { feedback }, cx);
            }
        });
        let (title, detail) = describe(&request, root, agent);
        let detail = Detail::new(&request, detail, root);
        Self {
            request,
            title,
            detail,
            chat,
            selected: 0,
            feedback,
            focus: cx.focus_handle(),
            _subscription: subscription,
        }
    }

    fn options(&self) -> Vec<PromptOption> {
        let always = |scope| Decision::AllowAlways(scope);
        let mut options = vec![("permission-yes", "Yes", Decision::Allow)];
        match self.request.remember {
            Some(Remember::Rules(_)) => options.extend([
                (
                    "permission-session",
                    "Yes, for this session",
                    always(RuleScope::Session),
                ),
                (
                    "permission-always",
                    "Yes, and don't ask again in this project",
                    always(RuleScope::Project),
                ),
                (
                    "permission-everywhere",
                    "Yes, and don't ask again in any project",
                    always(RuleScope::User),
                ),
            ]),
            Some(Remember::RulesEverywhere(_)) => options.push((
                "permission-everywhere",
                "Yes, and don't ask again in any project",
                always(RuleScope::User),
            )),
            Some(Remember::Session) => options.push((
                "permission-session",
                "Yes, for this session",
                always(RuleScope::Session),
            )),
            Some(Remember::ProjectRule) => options.push((
                "permission-always",
                "Yes, and don't ask again in this project",
                always(RuleScope::Project),
            )),
            Some(Remember::AcceptEdits) => options.push((
                "permission-always",
                "Yes, and accept all edits in this session",
                always(RuleScope::Session),
            )),
            None => {}
        }
        options.push(("permission-no", "No", Decision::Deny { feedback: None }));
        options
    }

    /// What the rules "don't ask again" would add allow, in words.
    fn rules(&self) -> Option<String> {
        match &self.request.remember {
            Some(Remember::Rules(rules) | Remember::RulesEverywhere(rules))
                if !rules.is_empty() =>
            {
                Some(wording::allowed(rules))
            }
            _ => None,
        }
    }

    fn answer(decision: Decision, cx: &mut Context<Self>) {
        cx.emit(CardEvent::Answered(decision));
    }

    /// What `key` answers: the marked option, "No" or one by its number.
    fn chosen_by(&self, key: &str) -> Option<Decision> {
        let options = self.options();
        let ix = match key {
            "enter" => self.selected,
            "escape" => options.len().checked_sub(1)?,
            _ => key.parse::<usize>().ok()?.checked_sub(1)?,
        };
        let (_, _, decision) = options.into_iter().nth(ix)?;
        Some(decision)
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let feedback_focus = self.feedback.read(cx).focus_handle(cx);
        if feedback_focus.is_focused(window) {
            if event.keystroke.key == "escape" {
                window.focus(&self.focus, cx);
                cx.stop_propagation();
            }
            return;
        }
        let options = self.options();
        let key = event.keystroke.key.as_str();
        if let Some(decision) = self.chosen_by(key) {
            Self::answer(decision, cx);
        } else if key == "up" {
            self.selected = self.selected.saturating_sub(1);
        } else if key == "down" && self.selected + 1 < options.len() {
            self.selected += 1;
        } else if key == "down" {
            window.focus(&feedback_focus, cx);
        } else if let Some(text) = typed_text(event) {
            cx.emit(CardEvent::Typed(text));
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn option_row(
        &self,
        index: usize,
        option: PromptOption,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, label, decision) = option;
        let theme = cx.theme();
        // Marked only while Enter would pick it, not while a draft has the keys.
        let selected = index == self.selected && self.focus.is_focused(window);
        let (background, foreground) = if selected {
            (spinner::accent(cx), theme.primary_foreground)
        } else {
            (theme.background, theme.foreground)
        };
        h_flex()
            .id(id)
            .test_support()
            .gap_3()
            .px_3()
            .py_1p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(if selected {
                spinner::accent(cx)
            } else {
                theme.border
            })
            .bg(background)
            .text_color(foreground)
            .cursor_pointer()
            .child(div().opacity(0.7).child((index + 1).to_string()))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SharedString::from(label)),
            )
            .on_click(cx.listener(move |_, _, _, cx| Self::answer(decision.clone(), cx)))
            .into_any_element()
    }
}

/// The text a key would have written in a text box, when it is the start of
/// words and not a shortcut.
pub(crate) fn typed_text(event: &KeyDownEvent) -> Option<String> {
    let modifiers = event.keystroke.modifiers;
    if modifiers.control || modifiers.platform {
        return None;
    }
    let text = event.keystroke.key_char.as_ref()?;
    let writes = |c: char| !c.is_control() && !c.is_whitespace();
    (!text.is_empty() && text.chars().all(writes)).then(|| text.clone())
}

/// A line that explains the question, found in tests by its text.
fn line(id: &'static str, text: String, color: gpui_kit::Hsla) -> impl IntoElement + Styled {
    let text = SharedString::from(text);
    div()
        .id(id)
        .test_support()
        .aria_label(text.clone())
        .text_color(color)
        .child(text)
}

impl Focusable for PermissionPrompt {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PermissionPrompt {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chat = self.chat.upgrade();
        let origin = chat.and_then(|chat| chat.read(cx).request_origin(&self.request));
        let options: Vec<AnyElement> = self
            .options()
            .into_iter()
            .enumerate()
            .map(|(index, option)| self.option_row(index, option, window, cx))
            .collect();
        let theme = cx.theme();
        v_flex()
            .id("permission-prompt")
            .test_support()
            .aria_label("Permission prompt")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .gap_2()
            .p_3()
            .rounded(theme.radius * 2.)
            .border_1()
            .border_color(spinner::accent(cx))
            .bg(theme.secondary)
            .children(origin.map(|origin| {
                let line = line("permission-origin", origin, theme.muted_foreground);
                line.text_caption()
            }))
            .child(
                div()
                    .id("permission-title")
                    .test_support()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .children(self.detail.render(&self.chat, cx))
            .children(
                self.request.description.clone().map(|said| {
                    line("permission-description", said, theme.muted_foreground).text_sm()
                }),
            )
            .children(
                self.rules()
                    .map(|rules| line("permission-rule", rules, theme.muted_foreground).text_sm()),
            )
            .children(options)
            .child(
                div()
                    .id("permission-feedback")
                    .test_support()
                    .px_1()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .child(Input::new(&self.feedback).appearance(false)),
            )
    }
}

#[cfg(test)]
mod tests;
