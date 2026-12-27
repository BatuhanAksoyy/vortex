//! What an `@` in a message can name: the project's files and folders.

use std::path::PathBuf;

use vortex_project::FileList;

use super::Project;

/// More than are read through; typing on narrows them down.
const MAX_FOUND: usize = 50;

/// The files and folders of `list` that git does not ignore, a folder with
/// a separator after its name.
pub(super) fn places(list: &FileList) -> Vec<PathBuf> {
    let listed = list.entries.iter().filter(|entry| !entry.ignored);
    listed
        .map(|entry| {
            if entry.is_dir {
                entry.path.join("")
            } else {
                entry.path.clone()
            }
        })
        .collect()
}

impl Project {
    /// The files and folders that match `typed`, best first, as a message
    /// names them.
    pub fn find(&self, typed: &str) -> Vec<String> {
        let places: Vec<_> = self.places.iter().map(PathBuf::as_path).collect();
        vortex_project::fuzzy_match(typed, &places, MAX_FOUND)
            .into_iter()
            .map(|found| vortex_sys::slashed(places[found.index]))
            .collect()
    }
}
