//! Who edited which file of the project, as far as Vortex saw it: the user
//! in its editor, and the sessions with their agent's edit tools. What a
//! command or another program wrote is not known.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Instant,
};

use gpui_kit::EntityId;

use super::Project;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hand {
    User,
    /// The agent of this chat.
    Agent(EntityId),
}

/// Who edited each file, and when they did last.
#[derive(Default)]
pub struct Edits(HashMap<(PathBuf, Hand), Instant>);

impl Edits {
    pub(super) fn add(&mut self, path: PathBuf, by: Hand) {
        self.0.insert((path, by), Instant::now());
    }
}

impl Project {
    pub fn edited(&mut self, path: &Path, by: Hand) {
        self.edits.add(path.to_path_buf(), by);
    }

    pub fn edits_since(&self, start: Instant) -> Vec<(PathBuf, Hand)> {
        let edits = self.edits.0.iter();
        edits
            .filter(|(_, at)| **at >= start)
            .map(|(edit, _)| edit.clone())
            .collect()
    }
}
