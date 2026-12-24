//! The folders sessions were started in, most recent first, kept across
//! restarts.

use std::path::{Path, PathBuf};

use anyhow::Context as _;

const MAX_KEPT: usize = 30;

#[derive(Default)]
pub struct RecentProjects {
    folders: Vec<PathBuf>,
    /// Where they are kept; `None` keeps none.
    file: Option<PathBuf>,
}

impl RecentProjects {
    /// What was kept in `file`. A missing or damaged one starts with
    /// `fallback`.
    pub fn load(file: PathBuf, fallback: impl FnOnce() -> Vec<PathBuf>) -> Self {
        Self {
            folders: read(&file).unwrap_or_else(fallback),
            file: Some(file),
        }
    }

    /// The folders, with those another window added. One that is not there
    /// now is kept: its drive may only be away.
    pub fn folders(&self) -> Vec<PathBuf> {
        let kept = self.file.as_deref().and_then(read);
        kept.unwrap_or_else(|| self.folders.clone())
    }

    /// Puts `folder` first, after what another window added.
    pub fn add(&mut self, folder: &Path) -> anyhow::Result<()> {
        self.folders = self.folders();
        if self.folders.first().is_some_and(|first| first == folder) {
            return Ok(());
        }
        self.folders.retain(|kept| kept != folder);
        self.folders.insert(0, folder.to_owned());
        self.folders.truncate(MAX_KEPT);
        self.write()
    }

    pub fn forget(&mut self, folder: &Path) -> anyhow::Result<()> {
        self.folders = self.folders();
        self.folders.retain(|kept| kept != folder);
        self.write()
    }

    fn write(&self) -> anyhow::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        std::fs::write(file, serde_json::to_string_pretty(&self.folders)?)
            .with_context(|| format!("cannot write {}", file.display()))
    }
}

fn read(file: &Path) -> Option<Vec<PathBuf>> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_used_comes_first_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data/projects.json");
        let [a, b] = ["a", "b"].map(|name| dir.path().join(name));
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let mut recent = RecentProjects::load(file.clone(), || vec![a.clone()]);
        recent.add(&b).unwrap();
        recent.add(&a).unwrap();
        let mut again = RecentProjects::load(file, Vec::new);
        assert_eq!(again.folders(), [a.clone(), b.clone()]);
        std::fs::remove_dir(&a).unwrap();
        assert_eq!(again.folders(), [a.clone(), b.clone()], "it may come back");
        again.forget(&a).unwrap();
        assert_eq!(again.folders(), [b]);
    }
}
