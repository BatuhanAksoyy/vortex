//! That a turn was still running when the conversation's session closed,
//! which the agent's own record does not tell from one that ended.

use std::time::{Duration, SystemTime};

use super::{KeptNotes, Note, seconds};

/// A turn cut off by closing the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// `None` when Vortex ended without closing it, as in a crash.
    pub at: Option<SystemTime>,
}

impl KeptNotes {
    /// Follows whether a turn runs; whether that changed. Noted as it
    /// starts, so that a turn cut off by a crash is known of too.
    pub fn set_running(&mut self, running: bool) -> bool {
        let changes = self.turn_open != running;
        if changes {
            self.turn_open = running;
            self.forget_unfinished();
            if running {
                self.notes.push(Note::Unfinished { stopped_at: None });
            }
            self.changed = true;
        }
        changes
    }

    /// The session closes with its turn running.
    pub fn stop(&mut self, now: SystemTime) {
        self.forget_unfinished();
        self.notes.push(Note::Unfinished {
            stopped_at: Some(seconds(now)),
        });
        self.changed = true;
    }

    /// The turn the conversation was closed in, if one ran.
    pub fn unfinished(&self) -> Option<Stopped> {
        self.notes.iter().find_map(|note| match note {
            Note::Unfinished { stopped_at } => Some(Stopped {
                at: stopped_at.map(|at| SystemTime::UNIX_EPOCH + Duration::from_secs(at)),
            }),
            _ => None,
        })
    }

    fn forget_unfinished(&mut self) {
        self.notes
            .retain(|note| !matches!(note, Note::Unfinished { .. }));
    }
}
