//! The conversations the user put away: out of the list, while what their
//! harnesses stored stays where it is. Vortex keeps which they are itself,
//! so it works the same for every harness.

use std::{collections::BTreeSet, path::Path};

use crate::kept_file::KeptFile;

const FILE: &str = "session-archive.json";

#[derive(Default)]
pub struct SessionArchive {
    file: KeptFile,
    ids: BTreeSet<String>,
}

impl SessionArchive {
    /// Those kept in `dir`; none are kept without one.
    pub fn in_dir(dir: Option<&Path>) -> Self {
        let file = KeptFile::in_dir(dir, FILE);
        let ids = file.read();
        Self { file, ids }
    }

    pub fn holds(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    /// Puts the conversations `ids` away, or when `away` is off, back in
    /// the list.
    pub fn put(&mut self, ids: &[String], away: bool) -> anyhow::Result<()> {
        let put = |held: &mut BTreeSet<String>| {
            held.retain(|id| !ids.contains(id));
            held.extend(ids.iter().filter(|_| away).cloned());
        };
        self.file.change(put)?;
        put(&mut self.ids);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::SessionArchive;

    #[test]
    fn what_is_put_away_outlives_the_window_and_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = SessionArchive::in_dir(Some(dir.path()));
        let mut second = SessionArchive::in_dir(Some(dir.path()));
        first.put(&["a".to_owned(), "b".to_owned()], true).unwrap();
        second.put(&["c".to_owned()], true).unwrap();
        first.put(&["b".to_owned()], false).unwrap();
        let kept = SessionArchive::in_dir(Some(dir.path()));
        assert_eq!(
            ["a", "b", "c"].map(|id| kept.holds(id)),
            [true, false, true]
        );
        assert!(!first.holds("b"));
    }
}
