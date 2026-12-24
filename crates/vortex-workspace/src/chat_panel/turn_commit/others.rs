//! Sessions beside each other in one project: which of the files waiting
//! for a commit are another one's.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use gpui_kit::{App, SharedString};
use vortex_git::Status;

use super::{ChatPanel, checkouts::Snapshot};
use crate::commit_review::File;

/// What a session changed that is not committed yet.
pub struct Uncommitted {
    session: SharedString,
    files: BTreeSet<PathBuf>,
}

/// What a chat is known to have changed: the files its turns did, and what
/// the files held as the turn that runs started.
pub(in crate::chat_panel) struct Own {
    files: BTreeSet<PathBuf>,
    before: Option<Snapshot>,
}

impl ChatPanel {
    pub fn uncommitted(&self, cx: &App) -> Option<Uncommitted> {
        let files = self.touched_files();
        let session = self.chat.read(cx).title().unwrap_or("New session");
        (!files.is_empty()).then(|| Uncommitted {
            session: session.to_owned().into(),
            files,
        })
    }

    fn touched_files(&self) -> BTreeSet<PathBuf> {
        let touched = self.turn.touched.iter();
        touched
            .flat_map(|(root, paths)| paths.iter().map(|path| root.join(path)))
            .collect()
    }

    pub(in crate::chat_panel) fn own_work(&self) -> Own {
        Own {
            files: self.touched_files(),
            before: self.turn.before.clone(),
        }
    }
}

impl Own {
    /// With what the turn that runs changed in the checkout `status` is of.
    pub(in crate::chat_panel) fn by_now(mut self, status: &Status) -> BTreeSet<PathBuf> {
        if let Some(before) = &self.before {
            let now = Snapshot::of(std::slice::from_ref(status));
            for (root, paths) in before.changed_since(&now) {
                self.files.extend(paths.iter().map(|path| root.join(path)));
            }
        }
        self.files
    }
}

/// Names in `files`, whose paths start at `root`, the session another file
/// than `own` is of, and leaves those out of the commit unless `asked` for;
/// never all of them.
pub(in crate::chat_panel) fn tell_apart(
    files: &mut [File],
    root: &Path,
    own: &BTreeSet<PathBuf>,
    others: &[Uncommitted],
    asked: bool,
) {
    for file in files.iter_mut() {
        let path = root.join(&file.path);
        let of = others.iter().find(|other| other.files.contains(&path));
        file.session = of
            .filter(|_| !own.contains(&path))
            .map(|other| other.session.clone());
    }
    let some_own = files.iter().any(|file| file.session.is_none());
    if some_own && !asked {
        for file in files {
            file.taken = file.session.is_none();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> File {
        File {
            path: path.to_owned(),
            original: None,
            letter: 'M',
            added: 1,
            removed: 0,
            session: None,
            taken: true,
        }
    }

    #[test]
    fn another_sessions_files_are_named_and_left_out() {
        let root = Path::new("/p");
        let own = BTreeSet::from([root.join("client.js")]);
        let others = [Uncommitted {
            session: "Fix the README".into(),
            files: BTreeSet::from([root.join("README.md"), root.join("client.js")]),
        }];
        let told = |asked| {
            let mut files = ["README.md", "client.js", "new.js"].map(file);
            tell_apart(&mut files, root, &own, &others, asked);
            files.map(|file| (file.session.is_some(), file.taken))
        };
        assert_eq!(told(false), [(true, false), (false, true), (false, true)]);
        assert_eq!(told(true), [(true, true), (false, true), (false, true)]);
        let mut only = [file("README.md")];
        tell_apart(&mut only, root, &own, &others, false);
        assert!(only[0].taken, "never a commit of nothing");
    }
}
