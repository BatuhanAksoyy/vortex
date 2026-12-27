//! A small JSON file in the data folder which every window reads and writes.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde::{Serialize, de::DeserializeOwned};

/// Without a path, as in tests, nothing is read or written.
#[derive(Default)]
pub struct KeptFile(Option<PathBuf>);

impl KeptFile {
    pub fn in_dir(dir: Option<&Path>, name: &str) -> Self {
        Self(dir.map(|dir| dir.join(name)))
    }

    /// What it holds; a missing or damaged one holds nothing.
    pub fn read<T: DeserializeOwned + Default>(&self) -> T {
        let text = self.0.as_deref().map(std::fs::read_to_string);
        let text = text.and_then(Result::ok);
        text.and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Changes what it holds now, as another window may have changed it too.
    pub fn change<T: Serialize + DeserializeOwned + Default>(
        &self,
        change: impl FnOnce(&mut T),
    ) -> anyhow::Result<()> {
        let Some(path) = &self.0 else {
            return Ok(());
        };
        let mut kept = self.read();
        change(&mut kept);
        let text = serde_json::to_string_pretty(&kept)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        // Renamed into place, so a crash never leaves half a file.
        let partial = path.with_extension("json.part");
        std::fs::write(&partial, text)
            .and_then(|()| std::fs::rename(&partial, path))
            .with_context(|| format!("cannot write {}", path.display()))
    }
}
