//! The sessions whose worktree was taken away, once its work was merged,
//! thrown away or there was none. What was said is still in the harness's
//! store, under a folder that git no longer names, so Vortex keeps which
//! they are, and what it takes to make the worktree again to go on there.

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};
use vortex_git::Worktree;

use crate::kept_file::KeptFile;

const FILE: &str = "ended-worktrees.json";
/// Past it the oldest go.
const MOST: usize = 50;

/// A session, and the worktree it was held in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    pub session: String,
    pub agent: String,
    pub title: String,
    /// When the worktree went.
    pub at: SystemTime,
    /// The folder in the worktree that the session worked in.
    pub folder: PathBuf,
    path: PathBuf,
    pub branch: String,
    base: String,
    main: PathBuf,
}

/// The session a tab shows, to be kept should its worktree go.
#[derive(Clone)]
pub struct Shown {
    pub session: String,
    pub agent: &'static str,
    pub title: String,
    pub folder: PathBuf,
}

impl Ended {
    pub fn new(shown: Shown, worktree: Worktree) -> Self {
        Self {
            session: shown.session,
            agent: shown.agent.to_owned(),
            title: shown.title,
            at: SystemTime::now(),
            folder: shown.folder,
            path: worktree.path,
            branch: worktree.branch,
            base: worktree.base,
            main: worktree.main,
        }
    }

    pub fn worktree(&self) -> Worktree {
        Worktree {
            path: self.path.clone(),
            branch: self.branch.clone(),
            base: self.base.clone(),
            main: self.main.clone(),
        }
    }
}

/// Those of every project, the last to end last.
#[derive(Default)]
pub struct EndedWorktrees(KeptFile);

impl EndedWorktrees {
    /// Those kept in `dir`; none are kept without one.
    pub fn in_dir(dir: Option<&Path>) -> Self {
        Self(KeptFile::in_dir(dir, FILE))
    }

    pub fn add(&self, ended: Ended) -> anyhow::Result<()> {
        self.0.change(|kept: &mut Vec<Ended>| {
            kept.retain(|it| it.session != ended.session);
            kept.push(ended);
            let past = kept.len().saturating_sub(MOST);
            kept.drain(..past);
        })
    }

    pub fn forget(&self, sessions: &[String]) -> anyhow::Result<()> {
        let held = |ended: &Ended| sessions.contains(&ended.session);
        if !self.0.read::<Vec<Ended>>().iter().any(held) {
            return Ok(());
        }
        self.0
            .change(|kept: &mut Vec<Ended>| kept.retain(|it| !held(it)))
    }

    /// Those of the repository whose main checkout is at `main` whose
    /// worktree is still gone.
    pub fn of(&self, main: &Path) -> Vec<Ended> {
        let mut kept: Vec<Ended> = self.0.read();
        kept.retain(|ended| ended.main == main && !ended.folder.exists());
        kept
    }

    /// The worktree that `folder` was in.
    pub fn at(&self, folder: &Path) -> Option<Worktree> {
        let kept: Vec<Ended> = self.0.read();
        let ended = kept.iter().rev().find(|ended| ended.folder == folder);
        ended.map(Ended::worktree)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(session: &str, name: &str) -> Ended {
        let shown = Shown {
            session: session.to_owned(),
            agent: "claude",
            title: "Fix the login".to_owned(),
            folder: format!("/gone/{name}/sub").into(),
        };
        let worktree = Worktree {
            path: format!("/gone/{name}").into(),
            branch: format!("vortex/{name}"),
            base: "main".to_owned(),
            main: "/p".into(),
        };
        Ended::new(shown, worktree)
    }

    #[test]
    fn a_session_is_kept_with_what_makes_its_worktree_again() {
        let dir = tempfile::tempdir().unwrap();
        let kept = EndedWorktrees::in_dir(Some(dir.path()));
        for (session, name) in [("a", "one"), ("b", "two"), ("a", "three")] {
            kept.add(ended(session, name)).unwrap();
        }
        let sessions = |main: &str| -> Vec<String> {
            let of = kept.of(Path::new(main)).into_iter();
            of.map(|ended| ended.session).collect()
        };
        assert_eq!(sessions("/p"), ["b", "a"]);
        assert_eq!(sessions("/other"), Vec::<String>::new());
        let tree = kept.at(Path::new("/gone/three/sub")).unwrap();
        assert_eq!(tree.branch, "vortex/three");
        assert_eq!(kept.at(Path::new("/gone/one/sub")), None);
        kept.forget(&["a".to_owned()]).unwrap();
        assert_eq!(sessions("/p"), ["b"]);
    }

    #[test]
    fn the_oldest_go_past_the_most() {
        let dir = tempfile::tempdir().unwrap();
        let kept = EndedWorktrees::in_dir(Some(dir.path()));
        for at in 0..=MOST {
            kept.add(ended(&at.to_string(), "one")).unwrap();
        }
        let of = kept.of(Path::new("/p"));
        assert_eq!((of.len(), of[0].session.as_str()), (MOST, "1"));
    }
}
