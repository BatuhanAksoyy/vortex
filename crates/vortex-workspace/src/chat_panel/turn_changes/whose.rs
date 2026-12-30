//! Whose a turn's changes are. The project's files are compared from the
//! turn's start to its end, and meanwhile the user, another session or
//! another program may have changed some too. Those Vortex saw somebody
//! else edit are left out; the ones it cannot tell, as a command of the
//! agent's may have written them, are asked about before they are undone.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui_kit::{Context, EntityId, Window};
use vortex_chat::alert::{self, Choice};
use vortex_git::{ChangedFile, Checkpoint};

use super::{ChatPanel, Way};
use crate::project::Hand;

/// Files named in the question before the rest are only counted.
const NAMED: usize = 5;

/// The files edited while the turn ran, as far as Vortex saw it.
#[derive(Default)]
pub(super) struct Hands {
    own: HashSet<PathBuf>,
    others: HashSet<PathBuf>,
}

impl Hands {
    pub(super) fn new(edits: Vec<(PathBuf, Hand)>, chat: EntityId) -> Self {
        let mut hands = Self::default();
        for (path, by) in edits {
            let files = match by {
                Hand::Agent(id) if id == chat => &mut hands.own,
                Hand::Agent(_) | Hand::User => &mut hands.others,
            };
            files.insert(path);
        }
        hands
    }

    /// By their real paths, as git names them.
    pub(super) fn real(self) -> Self {
        let real = |files: HashSet<PathBuf>| files.iter().map(|path| real(path)).collect();
        Self {
            own: real(self.own),
            others: real(self.others),
        }
    }

    /// Takes out of `files`, whose paths start at `root`, what only
    /// somebody else edited, and tells which of the rest may be somebody
    /// else's.
    pub(super) fn sort(&self, root: &Path, files: &mut Vec<ChangedFile>) -> Vec<PathBuf> {
        let is_in =
            |hands: &HashSet<PathBuf>, file: &ChangedFile| hands.contains(&root.join(&file.path));
        files.retain(|file| is_in(&self.own, file) || !is_in(&self.others, file));
        let doubtful = files
            .iter()
            .filter(|file| !is_in(&self.own, file) || is_in(&self.others, file));
        doubtful.map(|file| file.path.clone()).collect()
    }
}

/// A file that is gone is named by its folder's real path.
fn real(path: &Path) -> PathBuf {
    let gone = || {
        let folder = vortex_sys::canonical(path.parent()?).ok()?;
        Some(folder.join(path.file_name()?))
    };
    let found = vortex_sys::canonical(path).ok().or_else(gone);
    found.unwrap_or_else(|| path.to_path_buf())
}

impl ChatPanel {
    /// Puts the last turn's files back, or what was undone last again. The
    /// user says first what becomes of those that may not be the agent's.
    pub(super) fn put_back_asking(
        &mut self,
        way: Way,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let turn = self.changes.next(way);
        let Some(turn) = turn.filter(|turn| way == Way::Undo && !turn.doubtful.is_empty()) else {
            self.put_back(way, false, window, cx);
            return;
        };
        let title = "Undo what may not be the agent's?";
        let said = format!(
            "{} changed while it worked, but not only by its edits: a command it ran may have done \
             that, or you or another program.",
            named(&turn.doubtful)
        );
        let (panel, asked) = (cx.entity().downgrade(), turn.after.clone());
        let undo = |id, label: &'static str, all| {
            let (panel, asked) = (panel.clone(), asked.clone());
            Choice::new(id, label, move |window, cx| {
                let _ = panel.update(cx, |this, cx| this.undo_settled(&asked, all, window, cx));
            })
        };
        let all = undo("undo-all", "Undo all", true).danger();
        let mut choices = vec![Choice::cancel("cancel")];
        if turn.doubtful.len() < turn.files.len() {
            choices.extend([all, undo("undo-own", "Only its edits", false).main()]);
        } else {
            choices.push(all.main());
        }
        alert::ask(title, said, choices, window, cx);
    }

    /// The user said what becomes of the files in doubt of the turn that
    /// left the project as `asked`: they go with `all`, or stay as they are.
    fn undo_settled(
        &mut self,
        asked: &Checkpoint,
        all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let last = self.changes.done.last_mut();
        // The agent may have started and ended a turn by itself meanwhile.
        let Some(turn) = last.filter(|turn| turn.after == *asked) else {
            return;
        };
        let doubtful = std::mem::take(&mut turn.doubtful);
        turn.files
            .retain(|file| all || !doubtful.contains(&file.path));
        self.put_back(Way::Undo, false, window, cx);
    }
}

fn named(files: &[PathBuf]) -> String {
    let names: Vec<String> = (files.iter().take(NAMED))
        .map(|file| vortex_sys::slashed(file))
        .collect();
    match files.len().saturating_sub(NAMED) {
        0 => names.join(", "),
        more => format!("{} and {more} more", names.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> HashSet<PathBuf> {
        names
            .iter()
            .map(|name| Path::new("/p").join(name))
            .collect()
    }

    #[test]
    fn what_somebody_else_edited_is_left_out_and_the_unsure_told() {
        let hands = Hands {
            own: paths(&["own.rs", "both.rs"]),
            others: paths(&["users.rs", "both.rs"]),
        };
        let file = |name: &str| ChangedFile {
            path: name.into(),
            counts: None,
        };
        let mut files = ["both.rs", "made.rs", "own.rs", "users.rs"]
            .map(file)
            .to_vec();
        let doubtful = hands.sort(Path::new("/p"), &mut files);
        assert_eq!(files, ["both.rs", "made.rs", "own.rs"].map(file));
        assert_eq!(doubtful, ["both.rs", "made.rs"].map(PathBuf::from));
    }

    #[test]
    fn many_files_are_counted() {
        let files: Vec<PathBuf> = (0..7).map(|at| format!("{at}").into()).collect();
        assert_eq!(named(&files), "0, 1, 2, 3, 4 and 2 more");
        assert_eq!(named(&files[..1]), "0");
    }
}
