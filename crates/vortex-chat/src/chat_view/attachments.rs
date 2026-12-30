//! What goes with the next message: pictures and files, attached by
//! pasting, by dropping them on the chat or by picking them. They show as
//! cards above the message box until the message is sent.

use std::path::PathBuf;

use gpui_kit::prelude::*;
use gpui_kit::{
    ClipboardEntry, ClipboardItem, Context, PathPromptOptions, SharedString, TestSupportExt,
    Window,
    component::{
        Icon, Sizable,
        attachment::{
            Attachment as Card, AttachmentContent, AttachmentDescription, AttachmentTitle,
        },
        button::{Button, ButtonVariants},
        h_flex,
    },
    div,
};
use vortex_agent::{Message, Picture, SessionCommand};

use super::{ChatEvent, ChatView};
use crate::{
    attachment::{Attachment, Quote, load, message},
    scale::ScaledButton as _,
    slash,
    transcript::Status,
};

impl ChatView {
    /// Sends the composer's text with what is attached, or runs the text
    /// when it is a command Vortex answers itself.
    pub fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().trim().to_owned();
        if let Some(command) = slash::native(&text) {
            self.composer
                .update(cx, |composer, cx| composer.clean(window, cx));
            self.run_native(command, window, cx);
            return;
        }
        let message = self.box_message(cx);
        // While a turn runs, the message waits over the composer, in view.
        let waits = self.status() == Status::Running;
        if self.submit(message, window, cx) {
            self.clear_box(window, cx);
            if !waits {
                self.scroll_to_latest(cx);
            }
        }
    }

    /// The message the box's text and attachments make.
    pub(super) fn box_message(&self, cx: &Context<Self>) -> Message {
        let text = self.composer.read(cx).value().trim().to_owned();
        message(text, &self.attachments)
    }

    /// Empties the box once its message is sent.
    pub(super) fn clear_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.attachments.clear();
        self.composer
            .update(cx, |composer, cx| composer.clean(window, cx));
    }

    /// Sends `message` as the next one, or while a turn runs has it wait
    /// for the turn to end; `false` if it is not sent now (empty, a usage
    /// limit is reached, or the agent failed to start).
    pub fn submit(
        &mut self,
        message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if message.is_empty() || self.is_limited() {
            return false;
        }
        if self.status() == Status::Running {
            return self.send_while_running(message, window, cx);
        }
        let Some(commands) = self.ensure_session(window, cx) else {
            return false;
        };
        if !self.can_send_in_mode(window, cx) {
            return false;
        }
        self.drop_suggestion(window, cx);
        self.limit.cut = false;
        self.tell_held_warnings(cx);
        let change = self.transcript.push_user(message.clone());
        self.apply_change(change, cx);
        self.write_notes(false, cx);
        cx.emit(ChatEvent::TurnStarted);
        commands.try_send(SessionCommand::Send(message)).is_ok()
    }

    /// Sends `text` as the first message, or leaves it in the box when it
    /// cannot be sent now; `false` then.
    pub fn begin(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let sent = self.submit(text.into(), window, cx);
        if !sent {
            self.put_in_box(text.to_owned(), window, cx);
        }
        sent
    }

    /// Attaches `paths`: pictures by their contents, read in the
    /// background, and anything else by name.
    pub fn attach_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let attachments = cx
                .background_spawn(async move { paths.iter().map(|path| load(path)).collect() })
                .await;
            let _ = this.update(cx, |this, cx| this.attach(attachments, cx));
        })
        .detach();
    }

    /// Attaches the lines `from` to `to` of `file`, counted from 1, which
    /// say `text`.
    pub fn attach_lines(
        &mut self,
        file: &str,
        lines: [usize; 2],
        text: &str,
        cx: &mut Context<Self>,
    ) {
        self.attach(vec![Attachment::lines(file, lines, text)], cx);
    }

    /// Attaches a text with where it is from.
    pub fn attach_quote(&mut self, quote: &Quote, cx: &mut Context<Self>) {
        self.attach(vec![Attachment::quote(quote)], cx);
    }

    /// Takes back a withdrawn message's attachments, so it can be sent again.
    pub(super) fn restore_attachments(&mut self, message: Message, cx: &mut Context<Self>) {
        let pictures = message
            .pictures
            .into_iter()
            .map(|picture| Attachment::Picture {
                name: "Pasted image".into(),
                picture,
            });
        let files = message.files.into_iter().map(Attachment::File);
        self.attach(pictures.chain(files).collect(), cx);
    }

    /// A paste of pictures or copied files attaches them, and so does a
    /// long text; `false` lets the box paste text as usual.
    pub(super) fn paste(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        // Cells of a spreadsheet come with a picture of them.
        let written = item.entries().iter().any(
            |entry| matches!(entry, ClipboardEntry::String(text) if !text.text().trim().is_empty()),
        );
        let mut pictures = Vec::new();
        let mut paths = Vec::new();
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(_) if written => {}
                ClipboardEntry::Image(image) => pictures.push(Attachment::Picture {
                    name: "Pasted image".into(),
                    picture: Picture {
                        media_type: image.format.mime_type().to_owned(),
                        data: image.bytes.clone().into(),
                    },
                }),
                ClipboardEntry::ExternalPaths(external) => {
                    paths.extend_from_slice(external.paths());
                }
                ClipboardEntry::String(_) => {}
            }
        }
        if pictures.is_empty() && paths.is_empty() {
            return self.paste_long(item, cx);
        }
        self.attach(pictures, cx);
        if !paths.is_empty() {
            self.attach_paths(paths, cx);
        }
        true
    }

    pub(super) fn attach_button(cx: &Context<Self>) -> impl IntoElement + use<> {
        Button::new("chat-attach")
            .ghost()
            .control_icon(Icon::new(gpui_kit::assets::IconName::Paperclip))
            .tooltip("Attach files or pictures")
            .on_click(cx.listener(|_, _, window, cx| Self::pick_files(window, cx)))
    }

    fn pick_files(window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |this, cx| this.attach_paths(paths, cx));
            }
        })
        .detach();
    }

    /// The attached pictures and files above the message box.
    pub(super) fn render_attachments(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        if self.attachments.is_empty() {
            return None;
        }
        let cards = self
            .attachments
            .iter()
            .enumerate()
            .map(|(index, attachment)| Self::card(index, attachment, cx));
        Some(
            h_flex()
                .id("chat-attachments")
                .flex_wrap()
                .gap_2()
                .px_2()
                .pt_2()
                .children(cards),
        )
    }

    fn card(index: usize, attachment: &Attachment, cx: &Context<Self>) -> impl IntoElement + use<> {
        let title = attachment.title();
        let mut content = AttachmentContent::new().title(AttachmentTitle::new(title.clone()));
        if let Some(line) = attachment.description() {
            content = content.description(AttachmentDescription::new(line));
        }
        let mut card = Card::new()
            .id(SharedString::from(format!("chat-attachment-card-{index}")))
            .small()
            .tooltip(attachment.tip())
            .media(attachment.media())
            .content(content)
            .on_remove(cx.listener(move |this, _, _, cx| {
                // Removing is not a click on the card, which shows the picture.
                cx.stop_propagation();
                if index < this.attachments.len() {
                    this.attachments.remove(index);
                    this.keep_draft_soon(cx);
                    cx.notify();
                }
            }));
        match attachment {
            Attachment::Picture { picture, .. } => {
                let picture = picture.clone();
                card = card.on_click(cx.listener(move |this, _, window, cx| {
                    this.view_picture(picture.clone(), window, cx);
                }));
            }
            Attachment::Pasted(_) => {
                card = card.on_click(cx.listener(move |this, _, window, cx| {
                    this.open_pasted(index, window, cx);
                }));
            }
            Attachment::File(_) | Attachment::Note { .. } | Attachment::Lines { .. } => {}
        }
        div()
            .id(SharedString::from(format!("chat-attachment-{index}")))
            .test_support()
            .aria_label(SharedString::from(title))
            .child(card)
    }

    pub fn attach(&mut self, attachments: Vec<Attachment>, cx: &mut Context<Self>) {
        for attachment in attachments {
            if !self.attachments.contains(&attachment) {
                self.attachments.push(attachment);
            }
        }
        self.keep_draft_soon(cx);
        cx.notify();
    }
}
