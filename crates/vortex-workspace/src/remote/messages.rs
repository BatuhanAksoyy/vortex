//! What the phone says, and what Vortex says back first: watching a
//! session, writing to it, allowing a request, and the greeting.

use gpui_kit::{App, Context};
use vortex_agent::{Message, Picture};
use vortex_remote::{FromPhone, ToPhone, uploads::Piece};

use super::{Hub, sessions, theme};
use crate::chat_panel::ChatPanelEvent;

impl Hub {
    /// What the phone asked for, as the transport hands it over.
    pub fn handle(&mut self, message: FromPhone, cx: &mut Context<Self>) {
        self.on_message(message, cx);
    }

    /// The names the phone calls the open chats by.
    #[must_use]
    pub fn session_ids(&self) -> Vec<String> {
        self.chats
            .iter()
            .map(|chat| sessions::key(chat.panel.entity_id()))
            .collect()
    }

    pub(super) fn on_message(&mut self, message: FromPhone, cx: &mut Context<Self>) {
        match message {
            FromPhone::Watch { session } => {
                self.watching = self.find(&session).map(|chat| chat.panel.entity_id());
                if let Some(chat) = self
                    .chats
                    .iter_mut()
                    .find(|c| Some(c.panel.entity_id()) == self.watching)
                {
                    chat.sent.reset();
                    chat.asked = None;
                    chat.controls = None;
                }
                // The desktop reads the repository only while it shows it.
                self.read_repo(&session, cx);
                // At once, not after the pause that gathers streamed text: the
                // phone waits on this to show the chat's settings.
                self.flush(cx);
            }
            FromPhone::Send {
                session,
                text,
                attachments,
            } => self.send_message(&session, text, &attachments, cx),
            FromPhone::Attach {
                session,
                upload,
                name,
                media_type,
                part,
                parts,
                data,
            } => {
                let piece = Piece {
                    session,
                    upload,
                    name,
                    media_type,
                    part,
                    parts,
                    data,
                };
                if let Err(text) = self.uploads.receive(&piece) {
                    self.refuse(text);
                }
            }
            FromPhone::Answer {
                session,
                request,
                allow,
            } => self.answer(&session, &request, allow, cx),
            FromPhone::Picture {
                session,
                entry,
                index,
            } => self.send_picture(&session, entry, index, cx),
            FromPhone::Earlier { session, before } => self.send_earlier(&session, before, cx),
            page @ (FromPhone::Subagent { .. }
            | FromPhone::History { .. }
            | FromPhone::Processes { .. }
            | FromPhone::Commit { .. }) => self.on_page_request(page, cx),
            other => self.on_control(other, cx),
        }
    }

    /// The rows before `before`, for a phone that scrolled to the top of the
    /// latest ones it keeps.
    fn send_earlier(&self, session: &str, before: u64, cx: &mut Context<Self>) {
        let Some((chat, _)) = self.chat_of(session, cx) else {
            return;
        };
        let rows = super::sessions::entries_of(chat.read(cx));
        if let Some(connection) = &self.remote {
            for message in vortex_remote::earlier(session, &rows, before) {
                connection.remote.send(message);
            }
        }
    }

    /// Tells a phone that came which protocol Vortex speaks and how it looks.
    pub(super) fn greet(&self, cx: &App) {
        let Some(connection) = &self.remote else {
            return;
        };
        connection.remote.send(ToPhone::Hello {
            protocol: vortex_remote::PROTOCOL,
            vortex: vortex_remote::deploy::VERSION.to_owned(),
        });
        connection.remote.send(theme::current(cx));
        connection.remote.send(theme::all(cx));
    }

    /// Tells the phone the theme again, as the user changed it.
    pub fn theme_changed(&self, cx: &App) {
        let connection = self.remote.as_ref().filter(|_| self.online);
        if let Some(connection) = connection {
            connection.remote.send(theme::current(cx));
        }
    }

    /// Sends one picture of a row, in pieces; asked for by the phone when the
    /// row is on screen.
    fn send_picture(&self, session: &str, entry: u64, index: u32, cx: &mut Context<Self>) {
        let picture = self.chat_of(session, cx).and_then(|(chat, _)| {
            chat.read(cx)
                .remote_picture(entry, usize::try_from(index).unwrap_or(usize::MAX))
        });
        let messages = match picture {
            Some((media_type, data)) => {
                vortex_remote::pictures::pieces(session, entry, index, &media_type, &data)
            }
            None => vortex_remote::pictures::pieces(session, entry, index, "", &[]),
        };
        if let Some(connection) = &self.remote {
            for message in messages {
                connection.remote.send(message);
            }
        }
    }

    fn send_message(
        &mut self,
        session: &str,
        text: String,
        attachments: &[String],
        cx: &mut Context<Self>,
    ) {
        let Some((chat, window)) = self.chat_of(session, cx) else {
            // Its files would otherwise be held until the phone goes.
            self.uploads.take(session, attachments).ok();
            return self.refuse("That session is no longer open in Vortex.".to_owned());
        };
        let message = match self.attached(session, text, attachments) {
            Ok(message) => message,
            Err(text) => return self.refuse(text),
        };
        let refused = window.update(cx, |_, window, cx| {
            chat.update(cx, |chat, cx| {
                let limit = chat.remote_limit();
                refusal(chat.remote_send(message, window, cx), &limit)
            })
        });
        if let Ok(Some(text)) = refused {
            self.refuse(text);
        }
    }

    /// `text` with the files the phone sent for it: a picture the agent is
    /// shown as one, anything else saved where the agent can read it.
    pub(super) fn attached(
        &mut self,
        session: &str,
        text: String,
        ids: &[String],
    ) -> Result<Message, String> {
        let mut message = Message::from(text);
        let root = std::env::temp_dir().join("vortex-phone");
        for (id, upload) in ids.iter().zip(self.uploads.take(session, ids)?) {
            if upload.is_picture() {
                message.pictures.push(Picture {
                    media_type: upload.media_type,
                    data: upload.data.into(),
                });
            } else {
                let path = upload
                    .save(&root, id)
                    .map_err(|error| format!("{} could not be saved: {error}", upload.name))?;
                message.files.push(path);
            }
        }
        Ok(message)
    }

    fn answer(&mut self, session: &str, request: &str, allow: bool, cx: &mut Context<Self>) {
        let Some((chat, window)) = self.chat_of(session, cx) else {
            return;
        };
        // The browser asks about a site, not the agent: its panel answers.
        if chat.read(cx).remote_asks_site(request) {
            let panel = self
                .find(session)
                .and_then(|tracked| tracked.panel.upgrade());
            if let Some(panel) = panel {
                panel.update(cx, |_, cx| cx.emit(ChatPanelEvent::SiteAnswer(allow)));
            }
            return;
        }
        let request = request.to_owned();
        let _ = window.update(cx, |_, window, cx| {
            chat.update(cx, |chat, cx| {
                chat.remote_answer(&request, allow, window, cx);
            });
        });
    }
}

/// What the phone is told of a message it sent that was not: it would
/// otherwise wait on one that never went.
fn refusal(sent: Result<bool, String>, limit: &str) -> Option<String> {
    match sent {
        Ok(false) if !limit.is_empty() => {
            Some(format!("{limit}. Switch account or wait for the reset."))
        }
        Ok(_) => None,
        Err(text) => Some(text),
    }
}
