//! Building what the phone is told from the registered chats.

use std::{sync::LazyLock, time::SystemTime};

use gpui_kit::{AnyWindowHandle, Context, Entity, EntityId};
use vortex_chat::{ChatView, RowKind, RowStatus};
use vortex_remote::{
    Entry, EntryKind, EntryStatus, Harness, HarnessAccounts, Meter, PictureInfo, ProjectChoice,
    Session, SessionStatus, StartsOn, ToPhone,
};

use super::{Hub, Tracked};

/// The phone's first screen: the sessions, and where another may start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Listed {
    pub sessions: Vec<Session>,
    pub harnesses: Vec<Harness>,
    pub projects: Vec<ProjectChoice>,
}

/// What the phone was last told of the watched session beyond its rows.
pub(super) struct SessionTold {
    pub controls: vortex_remote::Controls,
    pub meters: Vec<Meter>,
    pub commands: Vec<vortex_remote::Command>,
}

impl SessionTold {
    /// What a phone that was told `before` has to be told.
    pub(super) fn since(&self, before: Option<&Self>) -> Vec<ToPhone> {
        let session = &self.controls.session;
        let mut messages = Vec::new();
        if before.map(|told| &told.controls) != Some(&self.controls) {
            messages.push(ToPhone::Controls(Box::new(self.controls.clone())));
        }
        if before.map(|told| &told.meters) != Some(&self.meters) {
            messages.push(ToPhone::Meters {
                session: session.clone(),
                meters: self.meters.clone(),
            });
        }
        if before.map(|told| &told.commands) != Some(&self.commands) {
            messages.push(ToPhone::Commands {
                session: session.clone(),
                commands: self.commands.clone(),
            });
        }
        messages
    }

    /// Has the settings and meters told again, as the phone may show a
    /// choice Vortex did not take; the commands did not change.
    pub(super) fn forget_settings(&mut self) {
        self.controls = vortex_remote::Controls::default();
        self.meters.clear();
    }
}

/// The name the phone calls a chat by. The number alone is another chat's
/// once Vortex starts again, and a phone would go on writing to that one.
pub(super) fn key(id: EntityId) -> String {
    static RUN: LazyLock<u128> = LazyLock::new(|| {
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        since.map_or(0, |since| since.as_millis())
    });
    format!("c{:x}-{}", *RUN, id.as_u64())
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

pub(super) fn entry_status(status: RowStatus) -> EntryStatus {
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
            cut: row.cut,
            edit: row.edit,
            files: row.files,
        })
        .collect()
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
        let (listed, accounts) = (self.listed(cx), self.accounts(cx));
        let told = self.told.take();
        if told.as_ref().map(|(told, _)| told) != Some(&listed) {
            self.tell(ToPhone::Sessions {
                sessions: listed.sessions.clone(),
                harnesses: listed.harnesses.clone(),
                projects: listed.projects.clone(),
                closes: true,
            });
        }
        if told.as_ref().map(|(_, told)| told) != Some(&accounts) {
            self.tell(ToPhone::Accounts {
                harnesses: accounts.clone(),
            });
        }
        self.told = Some((listed, accounts));
        let watching = self.watching;
        let mut messages = Vec::new();
        for tracked in &mut self.chats {
            let watched = Some(tracked.panel.entity_id()) == watching;
            messages.extend(tracked.changes(watched, cx));
        }
        for message in messages {
            self.tell(message);
        }
    }

    fn listed(&mut self, cx: &Context<Self>) -> Listed {
        let sessions = self.sessions(cx);
        let offered = self.offered(cx);
        let own = self.any_chat(cx).map(|chat| {
            let controls = chat.read(cx).remote_controls(cx);
            super::control::controls(String::new(), controls).harnesses
        });
        Listed {
            sessions,
            harnesses: own.unwrap_or(offered.harnesses),
            projects: offered.projects,
        }
    }

    fn any_chat(&self, cx: &Context<Self>) -> Option<Entity<ChatView>> {
        let mut panels = self.chats.iter().filter_map(|chat| chat.panel.upgrade());
        panels.next().map(|panel| panel.read(cx).chat().clone())
    }

    /// Every harness's accounts and their usage, the same for every chat.
    fn accounts(&self, cx: &Context<Self>) -> Vec<HarnessAccounts> {
        self.any_chat(cx).map_or_default(|chat| {
            let accounts = chat.read(cx).remote_accounts(cx);
            super::control::accounts(accounts)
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
                let status = if panel.is_waiting(cx) {
                    SessionStatus::Asking
                } else if chat.remote_running() {
                    SessionStatus::Running
                } else {
                    SessionStatus::Idle
                };
                let facts = chat.remote_facts(cx);
                let conversation = chat.session_id().filter(|_| !chat.is_blank());
                let idle = status == SessionStatus::Idle;
                Some(Session {
                    id: key(tracked.panel.entity_id()),
                    conversation: conversation.unwrap_or_default().to_owned(),
                    harness: facts.harness,
                    model: facts.model,
                    account: facts.account,
                    title: chat.title().unwrap_or("New session").to_owned(),
                    project: panel.project().read(cx).name(),
                    status,
                    ended: tracked.ended(facts.standing).filter(|_| idle),
                    // What a turn under way writes would have the list told
                    // again with every word.
                    said: if idle { facts.said } else { String::new() },
                    at: facts.at.filter(|_| idle),
                    unasked: facts.unasked,
                    starts_in: facts.starts_in,
                    starts_on: Some(StartsOn {
                        harness: chat.agent_name().to_owned(),
                        account: chat.account().unwrap_or_default().to_owned(),
                    }),
                })
            })
            .collect()
    }
}
