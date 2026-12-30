//! What the phone says, and what Vortex says back first: watching a
//! session, writing to it, allowing a request, and the greeting.

use gpui_kit::{App, Context, Window};
use vortex_agent::{Message, Picture};
use vortex_chat::{ChatView, RemoteAnswer};
use vortex_remote::{FromPhone, ToPhone, uploads::Piece};

use super::{Hub, sessions, theme};

/// Messages remembered as received: a phone sends one again soon or not at
/// all.
const MOST_RECEIVED: usize = 64;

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
            FromPhone::Watch { session } => self.watch(&session, cx),
            FromPhone::Send {
                session,
                text,
                attachments,
                waits,
                receipt,
            } => {
                let written = Written {
                    text,
                    attachments,
                    waits,
                };
                self.receive_message(&session, written, receipt, cx);
            }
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
                lasting,
                note,
            } => {
                let answer = match (allow, lasting) {
                    (true, true) => RemoteAnswer::Session,
                    (true, false) => RemoteAnswer::Once,
                    (false, _) => RemoteAnswer::No(Some(note).filter(|it| !it.trim().is_empty())),
                };
                self.answer(&session, &request, answer, cx);
            }
            FromPhone::Picture {
                session,
                entry,
                index,
            } => self.send_picture(&session, entry, index, cx),
            FromPhone::Earlier { session, before } => self.send_earlier(&session, before, cx),
            other => self.on_page_request(other, cx),
        }
    }

    fn watch(&mut self, session: &str, cx: &mut Context<Self>) {
        let watched = self.find(session).map(|chat| chat.panel.entity_id());
        self.watching = watched;
        let mut chats = self.chats.iter_mut();
        if let Some(chat) = chats.find(|chat| Some(chat.panel.entity_id()) == watched) {
            chat.forget_told();
            chat.unseen = false;
        }
        // The desktop reads the repository only while it shows it.
        self.read_repo(session, cx);
        // At once, not after the pause that gathers streamed text: the phone
        // waits on this to show the chat's settings.
        self.flush(cx);
    }

    /// The rows before `before`, for a phone that scrolled to the top of the
    /// latest ones it keeps.
    fn send_earlier(&self, session: &str, before: u64, cx: &mut Context<Self>) {
        let Some((chat, _)) = self.chat_of(session, cx) else {
            return;
        };
        let rows = super::sessions::entries_of(chat.read(cx));
        for message in vortex_remote::earlier(session, &rows, before) {
            self.tell(message);
        }
    }

    /// Tells a phone that came which protocol Vortex speaks and how it looks.
    pub(super) fn greet(&self, cx: &App) {
        self.tell(ToPhone::Hello {
            protocol: vortex_remote::PROTOCOL,
            vortex: vortex_remote::deploy::VERSION.to_owned(),
            receipts: true,
        });
        self.tell(theme::current(cx));
        self.tell(theme::all(cx));
    }

    /// Tells the phone the theme again, as the user changed it.
    pub fn theme_changed(&self, cx: &App) {
        if self.online {
            self.tell(theme::current(cx));
        }
    }

    /// Sends one picture of a row, in pieces; asked for by the phone when the
    /// row is on screen.
    fn send_picture(&self, session: &str, entry: u64, index: u32, cx: &mut Context<Self>) {
        let of_file = self.file_pictures.get(entry);
        let picture = of_file.or_else(|| {
            let (chat, _) = self.chat_of(session, cx)?;
            let index = usize::try_from(index).unwrap_or(usize::MAX);
            chat.read(cx).remote_picture(entry, index)
        });
        let messages = match picture {
            Some((media_type, data)) => {
                vortex_remote::pictures::pieces(session, entry, index, &media_type, &data)
            }
            None => vortex_remote::pictures::pieces(session, entry, index, "", &[]),
        };
        for message in messages {
            self.tell(message);
        }
    }

    /// Says that the message came, which the phone keeps until then. One
    /// whose word was lost on the way comes again, and goes on once.
    fn receive_message(
        &mut self,
        session: &str,
        written: Written,
        receipt: String,
        cx: &mut Context<Self>,
    ) {
        if self.received.contains(&receipt) {
            self.uploads.take(session, &written.attachments).ok();
            return self.tell(ToPhone::Received {
                receipt,
                taken: true,
            });
        }
        let refused = self.send_message(session, written, cx).err();
        let taken = refused.is_none();
        if let Some(text) = refused {
            self.refuse(text);
        }
        if receipt.is_empty() {
            return;
        }
        if taken {
            self.received.push_back(receipt.clone());
            let past = self.received.len().saturating_sub(MOST_RECEIVED);
            self.received.drain(..past);
        }
        self.tell(ToPhone::Received { receipt, taken });
    }

    /// # Errors
    /// What the phone is told when the message goes no further.
    fn send_message(
        &mut self,
        session: &str,
        written: Written,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some((chat, window)) = self.chat_of(session, cx) else {
            // Its files would otherwise be held until the phone goes.
            self.uploads.take(session, &written.attachments).ok();
            return Err("That session is no longer open in Vortex.".to_owned());
        };
        let message = self.attached(session, written.text, &written.attachments)?;
        let refused = window.update(cx, |_, window, cx| {
            chat.update(cx, |chat, cx| {
                deliver(chat, message, written.waits, window, cx)
            })
        });
        refused.ok().flatten().map_or(Ok(()), Err)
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

    fn answer(
        &mut self,
        session: &str,
        request: &str,
        answer: RemoteAnswer,
        cx: &mut Context<Self>,
    ) {
        let Some(tracked) = self.find(session) else {
            return;
        };
        let Some(panel) = tracked.panel.upgrade() else {
            return;
        };
        let _ = tracked.window.update(cx, |_, window, cx| {
            panel.update(cx, |panel, cx| {
                panel.answer_phone(request, answer, window, cx);
            });
        });
    }
}

/// Gives `message` to the chat; what the phone is told when it is not taken.
fn deliver(
    chat: &mut ChatView,
    message: Message,
    waits: bool,
    window: &mut Window,
    cx: &mut Context<ChatView>,
) -> Option<String> {
    if waits {
        return chat.remote_wait_for_limit(message, window, cx).err();
    }
    let limit = chat.remote_limit();
    refusal(chat.remote_send(message, window, cx), &limit)
}

/// A message as a phone sent it.
struct Written {
    text: String,
    /// By the ids their pieces came under.
    attachments: Vec<String>,
    /// For the usage limit in force to open.
    waits: bool,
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
