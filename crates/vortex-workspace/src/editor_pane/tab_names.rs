//! Telling open files of the same name apart, by the folders they are in.

use std::path::Path;

use gpui_kit::{App, Entity};

use super::{EditorPane, document::Document};

impl EditorPane {
    /// The folder to show beside each tab's name, where another tab has the
    /// same one.
    pub(super) fn tab_folders(&self, cx: &App) -> Vec<Option<String>> {
        let paths: Vec<Option<&Path>> = self
            .documents()
            .map(|document| document.read(cx).path())
            .collect();
        telling_folders(&paths)
    }

    /// What a question calls `document`: `iki/index.js` beside another
    /// `index.js`.
    pub(super) fn name_of(&self, document: &Entity<Document>, cx: &App) -> String {
        let at = self.documents().position(|open| open == document);
        let folder = at.and_then(|at| self.tab_folders(cx).swap_remove(at));
        let title = document.read(cx).title();
        folder.map_or_else(|| title.to_string(), |folder| format!("{folder}/{title}"))
    }
}

/// For each path whose name another one has too, the fewest folders above it
/// that no other of them ends with.
fn telling_folders(paths: &[Option<&Path>]) -> Vec<Option<String>> {
    let telling = |path: &Path| {
        let others: Vec<&Path> = paths
            .iter()
            .flatten()
            .copied()
            .filter(|other| *other != path && other.file_name() == path.file_name())
            .collect();
        if others.is_empty() {
            return None;
        }
        let folders = path.parent()?;
        let mut above = folders.ancestors().filter(|up| {
            let end = folders.strip_prefix(up).unwrap_or(folders);
            let same = |other: &&Path| other.parent().is_some_and(|it| it.ends_with(end));
            !end.as_os_str().is_empty() && !others.iter().any(same)
        });
        let end = above
            .next()
            .map_or(folders, |up| folders.strip_prefix(up).unwrap_or(folders));
        Some(vortex_sys::slashed(end))
    };
    paths.iter().map(|path| path.and_then(telling)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_of_the_same_name_show_their_folders() {
        let paths = [
            "/p/bir/index.js",
            "/p/iki/index.js",
            "/p/main.rs",
            "/p/a/ui/mod.rs",
            "/p/b/ui/mod.rs",
        ];
        let paths = paths.map(|path| Some(Path::new(path)));
        let folders = telling_folders(&paths);
        let shown: Vec<_> = folders.iter().map(Option::as_deref).collect();
        let telling = [Some("bir"), Some("iki"), None, Some("a/ui"), Some("b/ui")];
        assert_eq!(shown, telling);
        assert_eq!(telling_folders(&[None, paths[0]]), [None, None]);
    }
}
