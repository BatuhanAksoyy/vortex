use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

/// Calls `on_change` when any of the given files is created, modified or removed.
///
/// Parent directories are watched instead of the files themselves, because
/// editors often save by replacing the file and the files may not exist yet.
pub struct FileWatcher {
    _watcher: RecommendedWatcher,
    waits_for_folder: bool,
}

impl FileWatcher {
    pub fn new(
        files: &[PathBuf],
        on_change: impl Fn() + Send + Sync + 'static,
    ) -> anyhow::Result<Self> {
        // Events name files by their real path (`/private/var/…` on macOS
        // for `/var/…`), so a file under a linked folder is matched both ways.
        let targets: HashSet<PathBuf> = files
            .iter()
            .cloned()
            .chain(files.iter().filter_map(|file| real_path(file)))
            .chain(files.iter().filter_map(|file| missing_folder(file)))
            .collect();
        let mut watcher =
            notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
                if let Ok(event) = result
                    && is_relevant(&event, &targets)
                {
                    on_change();
                }
            })
            .context("cannot start file watcher")?;

        for dir in watched_dirs(files) {
            watcher
                .watch(&dir, RecursiveMode::NonRecursive)
                .with_context(|| format!("cannot watch {}", dir.display()))?;
        }
        Ok(Self {
            _watcher: watcher,
            waits_for_folder: files.iter().any(|file| missing_folder(file).is_some()),
        })
    }

    /// Whether some file's folder was not there yet. Its creation counts as
    /// a change, after which a new watcher can watch inside it.
    #[must_use]
    pub fn waits_for_folder(&self) -> bool {
        self.waits_for_folder
    }
}

fn is_relevant(event: &notify::Event, targets: &HashSet<PathBuf>) -> bool {
    !matches!(event.kind, EventKind::Access(_)) && event.paths.iter().any(|p| targets.contains(p))
}

/// `file` with its folder's links resolved; the file itself may not exist.
fn real_path(file: &Path) -> Option<PathBuf> {
    let folder = file.parent()?.canonicalize().ok()?;
    Some(folder.join(file.file_name()?))
}

/// The topmost folder on the way to `file` that does not exist.
fn missing_folder(file: &Path) -> Option<PathBuf> {
    let folders = file.ancestors().skip(1);
    let missing = folders.take_while(|folder| !folder.as_os_str().is_empty() && !folder.is_dir());
    missing.last().map(Path::to_path_buf)
}

/// Each file's folder or, until there is one, the closest folder above it.
fn watched_dirs(files: &[PathBuf]) -> HashSet<PathBuf> {
    files
        .iter()
        .filter_map(|file| file.ancestors().skip(1).find(|folder| folder.is_dir()))
        .map(Path::to_path_buf)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::FileWatcher;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn reports_changes_to_watched_file_only() {
        let dir = tempfile::tempdir().unwrap();
        let watched = dir.path().join("settings.json");
        let other = dir.path().join("other.json");
        let (sender, receiver) = mpsc::channel();
        let _watcher = FileWatcher::new(std::slice::from_ref(&watched), move || {
            let _ = sender.send(());
        })
        .unwrap();

        std::fs::write(&other, "{}").unwrap();
        assert!(receiver.recv_timeout(Duration::from_millis(300)).is_err());

        std::fs::write(&watched, "{}").unwrap();
        assert!(receiver.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn a_folder_made_later_is_told_and_then_watched() {
        let dir = tempfile::tempdir().unwrap();
        let watched = dir.path().join("vortex/settings.json");
        let (sender, receiver) = mpsc::channel();
        let watch = || {
            let sender = sender.clone();
            FileWatcher::new(std::slice::from_ref(&watched), move || {
                let _ = sender.send(());
            })
            .unwrap()
        };
        let waiting = watch();
        assert!(waiting.waits_for_folder());
        std::fs::create_dir(dir.path().join("vortex")).unwrap();
        assert!(receiver.recv_timeout(Duration::from_secs(5)).is_ok());

        let watching = watch();
        assert!(!watching.waits_for_folder());
        drop(waiting);
        while receiver.try_recv().is_ok() {}
        std::fs::write(&watched, "{}").unwrap();
        assert!(receiver.recv_timeout(Duration::from_secs(5)).is_ok());
    }
}
