//! Building what the phone is told from the registered chats.

use gpui_kit::{AnyWindowHandle, Context, Entity, EntityId};
use vortex_chat::{ChatView, RowKind, RowStatus};
use vortex_remote::{
    Entry, EntryKind, EntryStatus, Harness, HarnessAccounts, Meter, PictureInfo, Session,
    SessionStatus, ToPhone,
};

use super::{Hub, Tracked};

/// What the phone was last told of the watched session beyond its rows.
pub(super) struct SessionTold {
    controls: vortex_remote::Controls,
    meters: Vec<Meter>,
    commands: Vec<vortex_remote::Command>,
}

impl SessionTold {
    /// Has the settings and meters told again, as the phone may show a
    /// choice Vortex did not take; the commands did not change.
    pub(super) fn forget_settings(&mut self) {
        self.controls = vortex_remote::Controls::default();
        self.meters.clear();
    }
}

impl Hub {
    /// How many chats have a turn running, in `window` or in all.
    pub fn working(&self, window: Option<AnyWindowHandle>, cx: &gpui_kit::App) -> usize {
        let there = |chat: &&Tracked| window.is_none_or(|window| window == chat.window);
        let panels = self.chats.iter().filter(there);
        panels
            .filter_map(|chat| chat.panel.upgrade())
            .filter(|panel| panel.read(cx).is_working(cx))
            .count()
    }
}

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
        RowKind::Subagent => EntryKind::Subagent,
        RowKind::Thought => EntryKind::Thought,
    }
}

fn entry_status(status: RowStatus) -> EntryStatus {
    match status {
        RowStatus::Pending => EntryStatus::Pending,
        RowStatus::Ok => EntryStatus::Ok,
        RowStatus::Error => EntryStatus::Error,
    }
}

/// The chat's rows as a phone is told of them.
pub(super) fn entries_of(chat: &ChatView) -> Vec<Entry> {
    chat.remote_rows()
        .into_iter()
        .map(|row| Entry {
            id: row.id,
            kind: entry_kind(row.kind),
            text: row.text,
            detail: row.detail,
            status: row.status.map(entry_status),
            pictures: row
                .pictures
                .into_iter()
                .map(|(media_type, bytes)| PictureInfo { media_type, bytes })
                .collect(),
            at: row.at,
        })
        .collect()
}

impl Tracked {
    /// The repository of the chat's project, as the last reading has it: it
    /// is read where it is kept up, not here, as this runs on every flush.
    fn git_meter(&self, cx: &gpui_kit::App) -> Option<Meter> {
        let panel = self.panel.upgrade()?;
        let repo = panel.read(cx).project().read(cx).repo().clone();
        let repo = repo.read(cx);
        repo.status().map(super::git_meter::meter)
    }

    /// What the phone has not been told yet of this chat: a question the
    /// agent asks, and, while it is the one watched, its settings and rows.
    fn changes(
        &mut self,
        chat: &Entity<ChatView>,
        watched: bool,
        cx: &gpui_kit::App,
    ) -> Vec<ToPhone> {
        let chat_id = chat.entity_id();
        let chat = chat.read(cx);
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
                edit: ask.edit,
                questions: super::control::questions(ask.questions),
            }));
        }
        if !watched {
            return messages;
        }
        let controls = super::control::controls(id.clone(), chat.remote_controls(cx));
        let mut meters: Vec<Meter> = chat
            .remote_meters(chat_id, cx)
            .into_iter()
            .map(super::control::meter)
            .collect();
        meters.extend(self.git_meter(cx));
        let commands = super::control::commands(chat.remote_commands());
        let told = self.controls.take();
        if told.as_ref().map(|told| &told.controls) != Some(&controls) {
            messages.push(ToPhone::Controls(Box::new(controls.clone())));
        }
        if told.as_ref().map(|told| &told.meters) != Some(&meters) {
            messages.push(ToPhone::Meters {
                session: id.clone(),
                meters: meters.clone(),
            });
        }
        if told.as_ref().map(|told| &told.commands) != Some(&commands) {
            messages.push(ToPhone::Commands {
                session: id.clone(),
                commands: commands.clone(),
            });
        }
        self.controls = Some(SessionTold {
            controls,
            meters,
            commands,
        });
        let entries = entries_of(chat);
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
        let told = (self.sessions(cx), self.harnesses(cx), self.accounts(cx));
        let mut messages = Vec::new();
        let (told_sessions, told_accounts) = self
            .told
            .take()
            .map_or((None, None), |(s, h, a)| (Some((s, h)), Some(a)));
        let (sessions, harnesses, accounts) = told;
        if told_sessions.as_ref() != Some(&(sessions.clone(), harnesses.clone())) {
            messages.push(ToPhone::Sessions {
                sessions: sessions.clone(),
                harnesses: harnesses.clone(),
            });
        }
        if told_accounts.as_ref() != Some(&accounts) {
            messages.push(ToPhone::Accounts {
                harnesses: accounts.clone(),
            });
        }
        self.told = Some((sessions, harnesses, accounts));
        let watching = self.watching;
        for tracked in &mut self.chats {
            let Some(panel) = tracked.panel.upgrade() else {
                continue;
            };
            let chat = panel.read(cx).chat().clone();
            let watched = Some(tracked.panel.entity_id()) == watching;
            messages.extend(tracked.changes(&chat, watched, cx));
        }
        if let Some(connection) = &self.remote {
            for message in messages {
                connection.remote.send(message);
            }
        }
    }

    /// What a session may be started on: the same for every chat, so the
    /// first one says it.
    fn harnesses(&self, cx: &Context<Self>) -> Vec<Harness> {
        let chat = self
            .chats
            .iter()
            .find_map(|tracked| tracked.panel.upgrade())
            .map(|panel| panel.read(cx).chat().clone());
        let Some(chat) = chat else {
            return Vec::new();
        };
        super::control::controls(String::new(), chat.read(cx).remote_controls(cx)).harnesses
    }

    /// Every harness's accounts and their usage, the same for every chat.
    fn accounts(&self, cx: &Context<Self>) -> Vec<HarnessAccounts> {
        let chat = self
            .chats
            .iter()
            .find_map(|tracked| tracked.panel.upgrade())
            .map(|panel| panel.read(cx).chat().clone());
        chat.map_or_else(Vec::new, |chat| {
            super::control::accounts(chat.read(cx).remote_accounts(cx))
        })
    }

    fn sessions(&self, cx: &Context<Self>) -> Vec<Session> {
        let mut chats: Vec<&Tracked> = self.chats.iter().collect();
        chats.sort_by_key(|tracked| std::cmp::Reverse(tracked.active));
        chats
            .into_iter()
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
