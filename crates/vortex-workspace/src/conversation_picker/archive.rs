//! Archiving conversations: they leave the list, and nothing asks, as they
//! show again under "Archived" at its end.

use std::cmp::Reverse;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Window,
    component::{
        IconName, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        notification::Notification,
    },
};

use super::{ConversationPicker, menu::Held};

impl ConversationPicker {
    pub(super) fn is_archived(&self, held: &Held, cx: &App) -> bool {
        self.sessions.read(cx).is_archived(&held.session.id)
    }

    /// The conversations that match the search, and those of them that are
    /// archived.
    pub(super) fn matching(&self, cx: &App) -> (Vec<Held>, Vec<Held>) {
        let words = self.sought(cx);
        let own = self.sessions.read(cx).sessions().iter();
        let own = own.map(|session| Held {
            session: session.clone(),
            worktree: None,
        });
        let mut all: Vec<Held> = self.kept.iter().cloned().chain(own).collect();
        // One whose worktree went stands where it would without it.
        all.sort_by_key(|held| (!held.in_worktree(), Reverse(held.session.updated_at)));
        all.into_iter()
            .filter(|held| self.matches(held, &words))
            .partition(|held| !self.is_archived(held, cx))
    }

    /// The conversations that have a row now, as listed.
    pub(super) fn shown(&self, cx: &App) -> Vec<Held> {
        let (mut shown, archived) = self.matching(cx);
        if self.archived_show(cx) {
            shown.extend(archived);
        }
        shown
    }

    /// What is searched for is found among the archived ones too.
    fn archived_show(&self, cx: &App) -> bool {
        self.archived_shown || !self.sought(cx).is_empty()
    }

    /// How many are archived, and once asked for, which.
    pub(super) fn archived_rows(
        &self,
        archived: &[Held],
        window: &Window,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        if archived.is_empty() {
            return Vec::new();
        }
        let show = self.archived_show(cx);
        let icon = if show {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let fold = Button::new("conversations-archived")
            .ghost()
            .xsmall()
            .icon(icon)
            .label(format!("Archived ({})", archived.len()))
            .on_click(cx.listener(|this, _, _, cx| {
                this.archived_shown = !this.archived_shown;
                // What no longer shows must not be deleted unseen.
                this.choose_none(cx);
            }));
        let mut rows = vec![h_flex().flex_none().pt_3().child(fold).into_any_element()];
        if show {
            rows.extend(archived.iter().map(|held| self.row(held, window, cx)));
        }
        rows
    }

    /// Puts `chosen` away, or when `away` is off, back in the list.
    pub(super) fn archive(
        &mut self,
        mut chosen: Vec<Held>,
        away: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let why = chosen.first().and_then(|held| self.in_use(held, cx));
        chosen.retain(|held| self.in_use(held, cx).is_none());
        if let (true, Some(why)) = (chosen.is_empty(), why) {
            window.push_notification(Notification::info(why), cx);
            return;
        }
        self.choose_none(cx);
        let ids: Vec<_> = chosen.into_iter().map(|held| held.session.id).collect();
        let put = (self.sessions).update(cx, |sessions, cx| sessions.archive(&ids, away, cx));
        if let Err(error) = put {
            let note = Notification::error(format!("Not archived: {error:#}"));
            window.push_notification(note, cx);
        }
    }

    /// One worked in again is no longer put away.
    pub(super) fn bring_back(&self, held: &Held, cx: &mut Context<Self>) {
        if !self.is_archived(held, cx) {
            return;
        }
        let ids = [held.session.id.clone()];
        let back = (self.sessions).update(cx, |sessions, cx| sessions.archive(&ids, false, cx));
        if let Err(error) = back {
            log::warn!("cannot take a session out of the archive: {error:#}");
        }
    }
}
