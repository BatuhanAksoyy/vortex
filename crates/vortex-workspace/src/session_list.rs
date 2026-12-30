//! The conversations stored for the project, most recently active first,
//! which each chat's conversations page lists under day headings, like
//! Claude Desktop's, and how a row tells when each was active.

use std::{
    collections::HashSet,
    time::{Duration, SystemTime},
};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, EventEmitter, FontWeight, SharedString, Task, TestSupportExt,
    component::{ActiveTheme, h_flex, tooltip::Tooltip},
    div,
};
use vortex_agent::PastSession;

mod listing;
mod naming;

pub use listing::{Listing, merged};
pub use naming::ask as ask_name;

use crate::{
    ended_worktrees::{Ended, EndedWorktrees},
    session_archive::SessionArchive,
    session_names::SessionNames,
};
use vortex_chat::scale::ScaledText as _;

pub enum SessionListEvent {
    /// A listing finished.
    Loaded,
    /// The user wants the conversations read again.
    AskedAgain,
}

#[derive(Default)]
pub struct SessionList {
    sessions: Vec<PastSession>,
    /// Conversations with a turn running in one of the chats.
    running: HashSet<String>,
    loaded: bool,
    /// The harnesses whose conversations could not be read.
    unread: Vec<&'static str>,
    /// Those whose CLI was not found. One that is not installed has none to
    /// miss, so the list does not name it.
    absent: Vec<&'static str>,
    load: Option<Task<()>>,
    names: SessionNames,
    archive: SessionArchive,
    ended: EndedWorktrees,
}

impl EventEmitter<SessionListEvent> for SessionList {}

impl SessionList {
    pub fn set_running(&mut self, running: HashSet<String>, cx: &mut Context<Self>) {
        if self.running != running {
            self.running = running;
            cx.notify();
        }
    }

    /// Keeps the names given to conversations, which are archived, and which
    /// lost their worktree, in `dir`.
    pub fn keep_in(&mut self, dir: Option<&std::path::Path>) {
        self.names = SessionNames::in_dir(dir);
        self.archive = SessionArchive::in_dir(dir);
        self.ended = EndedWorktrees::in_dir(dir);
    }

    /// The conversations whose worktree was taken away.
    pub fn ended(&self) -> &EndedWorktrees {
        &self.ended
    }

    /// The worktrees of these conversations went.
    pub fn worktrees_ended(&self, ended: impl IntoIterator<Item = Ended>) {
        for ended in ended {
            if let Err(error) = self.ended.add(ended) {
                log::warn!("a session of a worktree is lost from the list: {error:#}");
            }
        }
    }

    /// Whether the user put conversation `id` away. It is listed still.
    pub fn is_archived(&self, id: &str) -> bool {
        self.archive.holds(id)
    }

    /// Puts the conversations `ids` away, or when `away` is off, back.
    pub fn archive(
        &mut self,
        ids: &[String],
        away: bool,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        self.archive.put(ids, away)?;
        cx.notify();
        Ok(())
    }

    /// Names conversation `id`, which shows in place of what the harness
    /// calls it from now on.
    pub fn rename(&mut self, id: &str, name: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.names.set(id, name)?;
        self.names.apply(&mut self.sessions);
        cx.emit(SessionListEvent::Loaded);
        cx.notify();
        Ok(())
    }

    /// Lists the conversations `gone` no longer: they were deleted.
    pub fn remove(&mut self, gone: &[String], cx: &mut Context<Self>) {
        self.sessions.retain(|session| !gone.contains(&session.id));
        if let Err(error) = self.ended.forget(gone) {
            log::warn!("a deleted session of a worktree stays listed: {error:#}");
        }
        cx.emit(SessionListEvent::Loaded);
        cx.notify();
    }

    /// The name the user gave conversation `id`, listed or not.
    pub fn name(&self, id: &str) -> Option<&str> {
        self.names.get(id)
    }

    /// The listed conversations, most recently active first.
    pub fn sessions(&self) -> &[PastSession] {
        &self.sessions
    }

    /// Whether a listing finished.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Whether a chat here runs a turn in the conversation `id`.
    pub fn is_running(&self, id: &str) -> bool {
        self.running.contains(id)
    }

    /// What a list says in place of rows: that there are none yet.
    pub fn note(&self) -> Option<String> {
        (self.loaded && self.sessions.is_empty() && self.unread.is_empty())
            .then(|| "No sessions in this folder yet.".to_owned())
    }

    /// Whose conversations the list leaves out, as they could not be read.
    pub fn unread(&self) -> Option<String> {
        let agents: Vec<&str> = (self.unread.iter())
            .map(|agent| vortex_chat::agent_title(agent))
            .collect();
        (!agents.is_empty())
            .then(|| format!("{} sessions could not be read.", agents.join(" and ")))
    }

    /// Whether `agent`'s conversations were read, so one of its that is not
    /// listed is gone.
    pub fn knows(&self, agent: &str) -> bool {
        !self.unread.contains(&agent) && !self.absent.contains(&agent)
    }

    /// Whether the conversation `id` is open in another process; `None`
    /// when it is not listed.
    pub fn open_elsewhere(&self, id: &str) -> Option<bool> {
        self.sessions
            .iter()
            .find(|session| session.id == id)
            .map(|session| session.open_elsewhere)
    }

    /// Lists the conversations `sessions` reads, replacing a listing still
    /// under way.
    pub fn reload(&mut self, listing: Listing, cx: &mut Context<Self>) {
        self.load = Some(cx.spawn(async move |this, cx| {
            let listed = cx.background_spawn(listing).await;
            let _ = this.update(cx, |this, cx| this.show(listed, cx));
        }));
    }

    fn show(&mut self, listed: listing::Listed, cx: &mut Context<Self>) {
        self.loaded = true;
        self.sessions = listed.sessions;
        self.names.apply(&mut self.sessions);
        self.unread = listed.unread;
        self.absent = listed.absent;
        cx.emit(SessionListEvent::Loaded);
        cx.notify();
    }
}

/// Who else has a conversation open.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Elsewhere {
    /// Another window of this Vortex, which picking it shows.
    Window,
    /// Another program, such as a terminal; picking it goes on in a copy.
    Program,
}

impl Elsewhere {
    fn told(self) -> (&'static str, &'static str) {
        match self {
            Self::Window => ("Open in another window", "Picking it shows that window."),
            Self::Program => (
                "Open in another program",
                "Open in another program. Continuing here makes a copy.",
            ),
        }
    }
}

/// When the conversation was last active, whether a chat here is working on
/// it, and who else has it open.
pub fn stamp(
    session: &PastSession,
    running: bool,
    elsewhere: Option<Elsewhere>,
    now: SystemTime,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    h_flex()
        .flex_none()
        .gap_1()
        .text_caption()
        .text_color(theme.muted_foreground)
        .when(running, |this| {
            this.child(
                div()
                    .id(SharedString::from(format!(
                        "session-running-{}",
                        session.id
                    )))
                    .test_support()
                    .aria_label("Running")
                    .size_1p5()
                    .rounded_full()
                    .bg(theme.primary),
            )
        })
        .when_some(elsewhere, |this, elsewhere| {
            let (label, tip) = elsewhere.told();
            this.child(
                div()
                    .id(SharedString::from(format!("session-open-{}", session.id)))
                    .test_support()
                    .aria_label(label)
                    .text_color(theme.success)
                    .child(label)
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx)),
            )
        })
        .child(ago(session.updated_at, now))
}

pub fn heading(text: &'static str, cx: &App) -> impl IntoElement + use<> {
    div()
        .px_2()
        .pt_3()
        .pb_1()
        .text_caption()
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// Which heading a conversation last active at `then` falls under, by the
/// local calendar.
pub fn day_group(then: SystemTime, today: jiff::civil::Date) -> &'static str {
    let day = jiff::Timestamp::try_from(then).map_or(today, |stamp| {
        stamp.to_zoned(jiff::tz::TimeZone::system()).date()
    });
    let days = today.since(day).map_or(0, |span| span.get_days()).max(0);
    match days {
        0 => "Today",
        1 => "Yesterday",
        2..7 => "Previous 7 days",
        7..30 => "Previous 30 days",
        _ => "Older",
    }
}

/// How long ago `then` was, in the largest whole unit: "now", "5m", "3h",
/// "2d", "6w", "1y".
pub fn ago(then: SystemTime, now: SystemTime) -> String {
    const UNITS: [(u64, &str); 5] = [
        (365 * 24 * 3600, "y"),
        (7 * 24 * 3600, "w"),
        (24 * 3600, "d"),
        (3600, "h"),
        (60, "m"),
    ];
    let seconds = now.duration_since(then).unwrap_or(Duration::ZERO).as_secs();
    UNITS.iter().find(|(unit, _)| seconds >= *unit).map_or_else(
        || "now".to_owned(),
        |(unit, name)| format!("{}{name}", seconds / unit),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_read_in_their_largest_unit() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_hours(400 * 24);
        let before = |seconds| now - Duration::from_secs(seconds);
        assert_eq!(ago(before(30), now), "now");
        assert_eq!(ago(before(5 * 60), now), "5m");
        assert_eq!(ago(before(3 * 3600 + 59), now), "3h");
        assert_eq!(ago(before(2 * 24 * 3600), now), "2d");
        assert_eq!(ago(before(6 * 7 * 24 * 3600), now), "6w");
        assert_eq!(ago(before(366 * 24 * 3600), now), "1y");
        assert_eq!(
            ago(now + Duration::from_secs(9), now),
            "now",
            "a clock ahead"
        );
    }

    #[test]
    fn conversations_fall_under_their_day() {
        let today = jiff::Zoned::now().date();
        let days_ago = |days: i64| {
            let day = today.checked_sub(jiff::Span::new().days(days)).unwrap();
            let noon = day
                .at(12, 0, 0, 0)
                .to_zoned(jiff::tz::TimeZone::system())
                .unwrap();
            SystemTime::from(noon.timestamp())
        };
        assert_eq!(day_group(days_ago(0), today), "Today");
        assert_eq!(day_group(days_ago(1), today), "Yesterday");
        assert_eq!(day_group(days_ago(6), today), "Previous 7 days");
        assert_eq!(day_group(days_ago(7), today), "Previous 30 days");
        assert_eq!(day_group(days_ago(30), today), "Older");
    }
}
