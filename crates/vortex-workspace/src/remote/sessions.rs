//! Building what the phone is told from the registered chats.

use gpui_kit::{AnyWindowHandle, Context, Entity, EntityId};
use vortex_chat::{ChatView, RowKind, RowStatus};
use vortex_remote::{Entry, EntryKind, EntryStatus, Session, SessionStatus, ToPhone};

use super::{Hub, Tracked};

/// The name the phone calls a chat by.
pub(super) fn key(id: EntityId) -> String {
    format!("c{}", id.as_u64())
}

fn entry_kind(kind: RowKind) -> EntryKind {
    match kind {
        RowKind::User => EntryKind::User,
        RowKind::Agent => EntryKind::Agent,
        RowKind::Tool => EntryKind::Tool,
        RowKind::Notice => EntryKind::Notice,
    }
}

fn entry_status(status: RowStatus) -> EntryStatus {
    match status {
        RowStatus::Pending => EntryStatus::Pending,
        RowStatus::Ok => EntryStatus::Ok,
        RowStatus::Error => EntryStatus::Error,
    }
}

impl Tracked {
    /// What the phone has not been told yet of this chat: a question the
    /// agent asks, and, while it is the one watched, its settings and rows.
    fn changes(&mut self, chat: &ChatView, watched: bool, cx: &gpui_kit::App) -> Vec<ToPhone> {
        let id = key(self.panel.entity_id());
        let mut messages = Vec::new();
        let ask = chat.remote_ask();
        if ask.as_ref().map(|ask| &ask.request) != self.asked.as_ref() {
            self.asked = ask.as_ref().map(|ask| ask.request.clone());
            messages.extend(ask.map(|ask| ToPhone::Permission {
                session: id.clone(),
                request: ask.request,
                title: ask.title,
                detail: ask.detail,
                questions: super::control::questions(ask.questions),
            }));
        }
        if !watched {
            return messages;
        }
        let controls = super::control::controls(id.clone(), chat.remote_controls(cx));
        if self.controls.as_ref() != Some(&controls) {
            self.controls = Some(controls.clone());
            messages.push(ToPhone::Controls(Box::new(controls)));
        }
        let entries: Vec<Entry> = chat
            .remote_rows()
            .into_iter()
            .map(|row| Entry {
                id: row.id,
                kind: entry_kind(row.kind),
                text: row.text,
                detail: row.detail,
                status: row.status.map(entry_status),
            })
            .collect();
        messages.extend(self.sent.changes(&id, &entries));
        messages
    }
}

impl Hub {
    pub(super) fn find(&self, session: &str) -> Option<&Tracked> {
        self.chats
            .iter()
            .find(|chat| key(chat.panel.entity_id()) == session)
    }

    pub(super) fn chat_of(
        &self,
        session: &str,
        cx: &Context<Self>,
    ) -> Option<(Entity<ChatView>, AnyWindowHandle)> {
        let tracked = self.find(session)?;
        let panel = tracked.panel.upgrade()?;
        Some((panel.read(cx).chat().clone(), tracked.window))
    }

    /// Tells the phone what changed since the last time.
    pub(super) fn flush(&mut self, cx: &mut Context<Self>) {
        if !self.online || !self.phone {
            return;
        }
        let sessions = self.sessions(cx);
        let mut messages = Vec::new();
        if sessions != self.told {
            self.told.clone_from(&sessions);
            messages.push(ToPhone::Sessions { sessions });
        }
        let watching = self.watching;
        for tracked in &mut self.chats {
            let Some(panel) = tracked.panel.upgrade() else {
                continue;
            };
            let chat = panel.read(cx).chat().clone();
            let watched = Some(tracked.panel.entity_id()) == watching;
            messages.extend(tracked.changes(chat.read(cx), watched, cx));
        }
        if let Some(connection) = &self.remote {
            for message in messages {
                connection.remote.send(message);
            }
        }
    }

    fn sessions(&self, cx: &Context<Self>) -> Vec<Session> {
        self.chats
            .iter()
            .filter_map(|tracked| {
                let panel = tracked.panel.upgrade()?;
                let panel = panel.read(cx);
                let chat = panel.chat().read(cx);
                let status = if chat.remote_asking() {
                    SessionStatus::Asking
                } else if chat.remote_running() {
                    SessionStatus::Running
                } else {
                    SessionStatus::Idle
                };
                let facts = chat.remote_facts(cx);
                Some(Session {
                    id: key(tracked.panel.entity_id()),
                    harness: facts.harness,
                    model: facts.model,
                    account: facts.account,
                    title: chat.title().unwrap_or("New session").to_owned(),
                    project: panel.project().read(cx).name(),
                    status,
                })
            })
            .collect()
    }
}
