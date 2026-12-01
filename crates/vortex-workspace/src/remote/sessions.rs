//! Building what the phone is told from the registered chats.

use gpui_kit::{AnyWindowHandle, Context, Entity, EntityId};
use vortex_chat::{ChatView, RowKind};
use vortex_remote::{Entry, EntryKind, Session, SessionStatus, ToPhone};

use super::{Hub, Tracked};

/// The name the phone calls a chat by.
fn key(id: EntityId) -> String {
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
        if !self.online {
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
            let chat = chat.read(cx);
            let id = key(tracked.panel.entity_id());
            let ask = chat.remote_ask();
            if ask.as_ref().map(|ask| &ask.request) != tracked.asked.as_ref() {
                tracked.asked = ask.as_ref().map(|ask| ask.request.clone());
                messages.extend(ask.map(|ask| ToPhone::Permission {
                    session: id.clone(),
                    request: ask.request,
                    title: ask.title,
                    detail: ask.detail,
                }));
            }
            if Some(tracked.panel.entity_id()) == watching {
                let entries: Vec<Entry> = chat
                    .remote_rows()
                    .into_iter()
                    .map(|row| Entry {
                        id: row.id,
                        kind: entry_kind(row.kind),
                        text: row.text,
                        detail: row.detail,
                    })
                    .collect();
                messages.extend(tracked.sent.changes(&id, &entries));
            }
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
