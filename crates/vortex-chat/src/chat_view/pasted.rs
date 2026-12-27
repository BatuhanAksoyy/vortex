//! Long text pasted into the message box: it becomes a card, so the words
//! being written stay in view, and opens to read, change or put in the box.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClipboardItem, Context, Entity, FocusHandle, Focusable as _, FontWeight, SharedString,
    TestSupportExt, Window, actions,
    component::{
        ActiveTheme, IconName,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Escape, Textarea, TextareaState},
        v_flex,
    },
    div,
};

use super::ChatView;
use crate::{attachment::Attachment, scale::ScaledButton as _};

actions!(
    chat,
    [
        /// Pastes text into the message box as it is, however long.
        PasteAsText
    ]
);

/// Characters that count for a line, so one endless line is long as well.
const LINE_CHARS: usize = 100;

#[derive(Default)]
pub(super) struct LongPastes {
    /// Lines a paste may have and still go in the box; `None` for any.
    most: Option<usize>,
    open: Option<Open>,
}

/// The paste shown over the chat, by its place among the attachments.
struct Open {
    index: usize,
    text: Entity<TextareaState>,
}

impl ChatView {
    /// How many lines a paste may have before it becomes a card; `None`
    /// pastes all of them into the box.
    pub fn set_longest_paste(&mut self, lines: Option<usize>) {
        self.pasted.most = lines;
    }

    /// Makes a card of the text in `item` when it is long.
    pub(super) fn paste_long(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        let Some(text) = item.text() else {
            return false;
        };
        let rows = text.lines().map(|line| line.len() / LINE_CHARS + 1);
        let long = (self.pasted.most).is_some_and(|most| rows.sum::<usize>() > most);
        if long {
            self.attach(vec![Attachment::Pasted(text)], cx);
        }
        long
    }

    /// Pastes the clipboard's text into the box, in place of the card the
    /// same text just became.
    pub fn paste_as_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        let Some(text) = text.filter(|text| !text.is_empty()) else {
            return;
        };
        if matches!(self.attachments.last(), Some(Attachment::Pasted(last)) if *last == text) {
            self.attachments.pop();
        }
        self.put_in_box(text, window, cx);
    }

    pub(super) fn put_in_box(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| {
            composer.replace(text, window, cx);
            composer.focus(window, cx);
        });
        cx.notify();
    }

    pub(super) fn open_pasted(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Attachment::Pasted(text)) = self.attachments.get(index) else {
            return;
        };
        let text = text.clone();
        let text = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
        text.update(cx, |text, cx| text.focus(window, cx));
        self.pasted.open = Some(Open { index, text });
        cx.notify();
    }

    /// Puts the open paste away with what was changed in it.
    pub(super) fn close_pasted(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Open { index, text }) = self.pasted.open.take() else {
            return false;
        };
        let text = text.read(cx).value().to_string();
        if text.trim().is_empty() {
            self.attachments.remove(index);
        } else if let Some(Attachment::Pasted(kept)) = self.attachments.get_mut(index) {
            *kept = text;
        }
        self.composer
            .update(cx, |composer, cx| composer.focus(window, cx));
        cx.notify();
        true
    }

    pub(super) fn pasted_focus(&self, cx: &App) -> Option<FocusHandle> {
        let Open { text, .. } = self.pasted.open.as_ref()?;
        Some(text.read(cx).focus_handle(cx))
    }

    fn move_pasted_to_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Open { index, text }) = self.pasted.open.take() else {
            return;
        };
        self.attachments.remove(index);
        let text = text.read(cx).value().to_string();
        self.put_in_box(text, window, cx);
    }

    pub(super) fn render_open_paste(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let Open { text, .. } = self.pasted.open.as_ref()?;
        let theme = cx.theme();
        let title = Attachment::Pasted(text.read(cx).value().to_string()).title();
        let page = v_flex()
            .size_full()
            .gap_2()
            .p_3()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_lg()
            .text_sm()
            .child(Self::paste_header(title, cx))
            .child(
                div()
                    .id("chat-pasted-text")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .child(Textarea::new(text).h_full().aria_label("Pasted text")),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("chat-pasted-to-box")
                            .ghost()
                            .control()
                            .label("Put in Message Box")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.move_pasted_to_box(window, cx);
                            })),
                    )
                    .child(
                        Button::new("chat-pasted-done")
                            .primary()
                            .control()
                            .label("Done")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_pasted(window, cx);
                            })),
                    ),
            );
        Some(
            div()
                .id("chat-pasted")
                .test_support()
                .absolute()
                .inset_0()
                .p_3()
                .occlude()
                .bg(theme.overlay)
                .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                    this.close_pasted(window, cx);
                    cx.stop_propagation();
                }))
                .child(page),
        )
    }

    fn paste_header(title: String, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .justify_between()
            .child(
                div()
                    .id("chat-pasted-title")
                    .test_support()
                    .aria_label(SharedString::from(title.clone()))
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                Button::new("chat-pasted-close")
                    .ghost()
                    .control_icon(IconName::Close)
                    .tooltip("Close")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_pasted(window, cx);
                    })),
            )
    }
}
