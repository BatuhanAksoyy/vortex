//! What the changed files hold at one moment, to tell later which of them
//! changed since: those are what a turn of an agent's work changed.

use std::{
    collections::HashMap,
    fs::File,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    io::{BufRead as _, BufReader},
    path::{Path, PathBuf},
};

use crate::Status;

/// A larger file, as a model or a video that waits to be ignored, is told by
/// its size and when it was written: reading it at each turn takes minutes.
const LARGEST_READ: u64 = 10 * 1024 * 1024;

/// Each changed file's contents, as a hash, by its path from the
/// repository's top; a removed file has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fingerprint(HashMap<PathBuf, Option<u64>>);

impl Fingerprint {
    /// Reads the files `status` lists as changed.
    #[must_use]
    pub fn of(status: &Status) -> Self {
        let files = status.changes.iter().map(|change| {
            let hash = hash_of(&status.root.join(&change.path));
            (change.path.clone(), hash.ok())
        });
        Self(files.collect())
    }

    /// Whether `path` was among the changed files.
    #[must_use]
    pub fn holds(&self, path: &Path) -> bool {
        self.0.contains_key(path)
    }

    /// The files changed in `later` that are not as they were in `self`,
    /// sorted.
    #[must_use]
    pub fn changed_since(&self, later: &Self) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = later
            .0
            .iter()
            .filter(|(path, hash)| self.0.get(*path) != Some(hash))
            .map(|(path, _)| path.clone())
            .collect();
        paths.sort();
        paths
    }
}

fn hash_of(path: &Path) -> std::io::Result<u64> {
    let mut hasher = DefaultHasher::new();
    let file = File::open(path)?;
    let about = file.metadata()?;
    if about.len() > LARGEST_READ {
        (about.len(), about.modified()?).hash(&mut hasher);
        return Ok(hasher.finish());
    }
    let mut read = BufReader::with_capacity(64 * 1024, file);
    loop {
        let bytes = read.fill_buf()?;
        let length = bytes.len();
        if length == 0 {
            return Ok(hasher.finish());
        }
        hasher.write(bytes);
        read.consume(length);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::Fingerprint;

    #[test]
    fn only_what_changed_in_between_is_reported() {
        let dir = crate::tests::repository();
        let root = dir.path();
        fs::write(root.join("kept.txt"), "the user's edit\n").expect("write");
        let before = Fingerprint::of(&crate::status(root).expect("status"));
        fs::write(root.join("new.txt"), "the agent's\n").expect("write");
        let after = Fingerprint::of(&crate::status(root).expect("status"));
        assert_eq!(
            before.changed_since(&after),
            [std::path::PathBuf::from("new.txt")]
        );
        fs::write(root.join("kept.txt"), "the agent's too\n").expect("write");
        let last = Fingerprint::of(&crate::status(root).expect("status"));
        assert_eq!(before.changed_since(&last).len(), 2);
    }

    #[test]
    fn a_huge_file_is_told_apart_without_reading_it() {
        let dir = crate::tests::repository();
        let root = dir.path();
        // It takes no room on the disk, but reading it would take the memory.
        let huge = fs::File::create(root.join("huge.bin")).expect("create");
        huge.set_len(1 << 40).expect("grow");
        let read = || Fingerprint::of(&crate::status(root).expect("status"));
        let before = read();
        assert_eq!(before.changed_since(&read()).len(), 0);
        huge.set_len((1 << 40) + 1).expect("grow");
        assert_eq!(before.changed_since(&read()).len(), 1);
    }
}
