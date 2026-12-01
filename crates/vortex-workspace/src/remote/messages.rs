//! What the phone says, and what Vortex says back first: watching a
//! session, writing to it, allowing a request, and the greeting.

use gpui_kit::{App, Context};
use vortex_remote::{FromPhone, ToPhone};

use super::{Hub, sessions, theme};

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
                self.changed(cx);
            }
            FromPhone::Send { session, text } => self.send_text(&session, &text, cx),
            FromPhone::Answer {
                session,
                request,
                allow,
            } => self.answer(&session, &request, allow, cx),
            other => self.on_control(other, cx),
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
    }

    /// Tells the phone the theme again, as the user changed it.
    pub fn theme_changed(&self, cx: &App) {
        let connection = self.remote.as_ref().filter(|_| self.online);
        if let Some(connection) = connection {
            connection.remote.send(theme::current(cx));
        }
    }

    fn send_text(&mut self, session: &str, text: &str, cx: &mut Context<Self>) {
        let Some((chat, window)) = self.chat_of(session, cx) else {
            return;
        };
        let text = text.to_owned();
        let _ = window.update(cx, |_, window, cx| {
            chat.update(cx, |chat, cx| chat.remote_send(&text, window, cx));
        });
    }

    fn answer(&mut self, session: &str, request: &str, allow: bool, cx: &mut Context<Self>) {
        let Some((chat, window)) = self.chat_of(session, cx) else {
            return;
        };
        let request = request.to_owned();
        let _ = window.update(cx, |_, window, cx| {
            chat.update(cx, |chat, cx| {
                chat.remote_answer(&request, allow, window, cx);
            });
        });
    }
}
