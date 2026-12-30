//! The working tree at one moment, to say later what changed since and to
//! put it back: what a turn of an agent's work did, whether or not the
//! agent committed it. Each is a git tree written to a folder of its own,
//! so nothing is added to the user's repository, and the folder goes with
//! the [`Checkpoints`].

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use anyhow::{Context as _, bail};
use tempfile::TempDir;

use crate::{PLAIN_DIFF, git_with, line, line_of, write::git_fed_with};

/// A larger file is left as the last commit has it: it is nothing an agent
/// wrote by hand, and each checkpoint would hold a copy.
const LARGEST_FILE: u64 = 10 * 1024 * 1024;

pub struct Checkpoints {
    dir: TempDir,
    /// The index in it is one, for whoever reads the working tree now.
    reading: Mutex<()>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    root: PathBuf,
    tree: String,
    /// `None` where no branch is checked out.
    branch: Option<String>,
}

/// A file that differs between two checkpoints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedFile {
    /// From the repository's top folder.
    pub path: PathBuf,
    /// Lines; `None` for a binary file.
    pub counts: Option<crate::Counts>,
}

/// What became of putting a turn's files back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undone {
    All,
    /// Nothing was touched: these were changed again since.
    ChangedSince(Vec<PathBuf>),
}

impl Checkpoint {
    /// Whether another branch was checked out by `later`, so that the files
    /// differ by more than the work done.
    #[must_use]
    pub fn left_branch(&self, later: &Self) -> bool {
        self.branch != later.branch
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl Checkpoints {
    /// # Errors
    /// When no temporary folder can be made.
    pub fn new() -> anyhow::Result<Self> {
        let dir = tempfile::Builder::new().prefix("vortex-turns-").tempdir()?;
        std::fs::create_dir(dir.path().join("objects"))?;
        Ok(Self {
            dir,
            reading: Mutex::new(()),
        })
    }

    /// The working tree of the repository `project` lies in as it is now,
    /// with what git does not know yet and without what it ignores.
    ///
    /// # Errors
    /// When `git` cannot run or `project` is not in a repository.
    pub fn take(&self, project: &Path) -> anyhow::Result<Checkpoint> {
        let _reading = self.reading();
        self.read(project)
    }

    fn reading(&self) -> MutexGuard<'_, ()> {
        self.reading.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn read(&self, project: &Path) -> anyhow::Result<Checkpoint> {
        let root = crate::top_folder(project)?;
        let own = self.own(&root)?;
        let index = root.join(line_of(&root, &["rev-parse", "--git-path", "index"])?);
        // With the user's index as a start, git reads only changed files.
        if index.exists() {
            std::fs::copy(&index, &own.index).context("cannot copy the index")?;
        } else if Path::new(&own.index).exists() {
            std::fs::remove_file(&own.index)?;
        }
        let list = [
            "ls-files",
            "-z",
            "--modified",
            "--deleted",
            "--others",
            "--exclude-standard",
        ];
        let listed = git_with(&root, &list, &[0], &own.variables())?;
        let changed: BTreeSet<&[u8]> = listed
            .stdout
            .split(|byte| *byte == 0)
            // A folder is a repository of its own.
            .filter(|path| !path.is_empty() && !path.ends_with(b"/"))
            .filter(|path| is_kept(&root, path))
            .collect();
        let input = changed.into_iter().collect::<Vec<_>>().join(&0);
        let add = ["update-index", "--add", "--remove", "-z", "--stdin"];
        git_fed_with(&root, &add, &input, &own.variables())?;
        let tree = git_with(&root, &["write-tree"], &[0], &own.variables())?;
        let branch = git_with(&root, &["symbolic-ref", "-q", "HEAD"], &[0, 1], &[])?;
        let branch = String::from_utf8_lossy(&branch.stdout).trim().to_owned();
        Ok(Checkpoint {
            tree: String::from_utf8_lossy(&tree.stdout).trim().to_owned(),
            branch: Some(branch).filter(|name| !name.is_empty()),
            root,
        })
    }

    /// The files that differ between two checkpoints of one repository, by
    /// path.
    ///
    /// # Errors
    /// When `git` cannot run.
    pub fn changed(
        &self,
        before: &Checkpoint,
        after: &Checkpoint,
    ) -> anyhow::Result<Vec<ChangedFile>> {
        let args = [
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            "--numstat",
            &before.tree,
            &after.tree,
        ];
        let own = self.own(&before.root)?;
        let output = git_with(&before.root, &args, &[0], &own.variables())?;
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        Ok(text.split('\0').filter_map(changed_file).collect())
    }

    /// What changed in `files` between two checkpoints, as a patch.
    ///
    /// # Errors
    /// When `git` cannot run.
    pub fn patch(
        &self,
        before: &Checkpoint,
        after: &Checkpoint,
        files: &[ChangedFile],
    ) -> anyhow::Result<String> {
        let mut args = vec!["--literal-pathspecs"];
        args.extend(PLAIN_DIFF);
        args.extend([before.tree.as_str(), after.tree.as_str(), "--"]);
        // Named only where some are left out: a turn may change more files
        // than a command line holds.
        if self.changed(before, after)?.len() > files.len() {
            args.extend(files.iter().filter_map(|file| file.path.to_str()));
        }
        let own = self.own(&before.root)?;
        let output = git_with(&before.root, &args, &[0], &own.variables())?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Puts `files`, which changed from `before` to `after`, back as they
    /// were before, and leaves the others and the index be. One changed
    /// again since stops it, unless `anyway`.
    ///
    /// # Errors
    /// When `git` cannot run, or another branch is checked out by now.
    pub fn undo(
        &self,
        before: &Checkpoint,
        after: &Checkpoint,
        files: &[ChangedFile],
        anyway: bool,
    ) -> anyhow::Result<Undone> {
        let _reading = self.reading();
        let now = self.read(&before.root)?;
        if after.left_branch(&now) {
            bail!("Another branch is checked out now.");
        }
        let turn: BTreeSet<PathBuf> = files.iter().map(|file| file.path.clone()).collect();
        let since = self.paths(after, &now)?;
        let since: Vec<PathBuf> = turn.intersection(&since).cloned().collect();
        if !since.is_empty() && !anyway {
            return Ok(Undone::ChangedSince(since));
        }
        // Git refuses a path that is on neither side by now.
        let differing = self.paths(before, &now)?;
        let paths: Vec<&str> = turn
            .intersection(&differing)
            .filter_map(|path| path.to_str())
            .collect();
        if paths.is_empty() {
            return Ok(Undone::All);
        }
        let source = format!("--source={}", before.tree);
        let restore = [
            "restore",
            source.as_str(),
            "--worktree",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ];
        let own = self.own(&before.root)?;
        let input = paths.join("\0");
        git_fed_with(&before.root, &restore, input.as_bytes(), &own.variables())?;
        Ok(Undone::All)
    }

    fn paths(&self, before: &Checkpoint, after: &Checkpoint) -> anyhow::Result<BTreeSet<PathBuf>> {
        let changed = self.changed(before, after)?.into_iter();
        Ok(changed.map(|file| file.path).collect())
    }

    /// Where git keeps what is written for a checkpoint of `root`.
    fn own(&self, root: &Path) -> anyhow::Result<Own> {
        let common = root.join(line(root, "--git-common-dir")?);
        let text = |path: PathBuf| {
            let text = path.to_str().map(str::to_owned);
            text.with_context(|| format!("{} is not text", path.display()))
        };
        Ok(Own {
            index: text(self.dir.path().join("index"))?,
            objects: text(self.dir.path().join("objects"))?,
            shared: text(common.join("objects"))?,
        })
    }
}

struct Own {
    index: String,
    objects: String,
    shared: String,
}

impl Own {
    fn variables(&self) -> [(&str, &str); 3] {
        [
            ("GIT_INDEX_FILE", &self.index),
            ("GIT_OBJECT_DIRECTORY", &self.objects),
            ("GIT_ALTERNATE_OBJECT_DIRECTORIES", &self.shared),
        ]
    }
}

fn is_kept(root: &Path, path: &[u8]) -> bool {
    let path = root.join(String::from_utf8_lossy(path).as_ref());
    path.symlink_metadata()
        .map_or(true, |file| file.len() <= LARGEST_FILE)
}

/// `3\t1\tsrc/main.rs`, with dashes for a binary file's lines.
fn changed_file(said: &str) -> Option<ChangedFile> {
    let mut parts = said.splitn(3, '\t');
    let (added, removed) = (parts.next()?.trim(), parts.next()?);
    let path = vortex_sys::native(parts.next()?);
    let counts = added.parse().ok().zip(removed.parse().ok());
    Some(ChangedFile {
        path,
        counts: counts.map(|(added, removed)| crate::Counts { added, removed }),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn read(root: &Path, name: &str) -> Option<String> {
        fs::read_to_string(root.join(name)).ok()
    }

    fn names(changed: &[ChangedFile]) -> Vec<String> {
        let names = changed.iter().map(|file| vortex_sys::slashed(&file.path));
        names.collect()
    }

    /// A repository where the user edited `kept.txt`, then a turn edited
    /// it further, made two files and removed `old.txt`.
    fn turn() -> (TempDir, Checkpoints, [Checkpoint; 2]) {
        let dir = crate::tests::repository();
        let root = dir.path();
        let points = Checkpoints::new().unwrap();
        fs::write(root.join("kept.txt"), "the user's\n").unwrap();
        fs::write(root.join("mine.txt"), "not in git\n").unwrap();
        let before = points.take(root).unwrap();
        fs::write(root.join("kept.txt"), "the user's\nthe agent's\n").unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/new.txt"), "new\n").unwrap();
        fs::write(root.join("mine.txt"), "changed\n").unwrap();
        fs::remove_file(root.join("old.txt")).unwrap();
        let after = points.take(root).unwrap();
        (dir, points, [before, after])
    }

    #[test]
    fn a_turn_is_told_apart_from_what_was_changed_before_it() {
        let (dir, points, [before, after]) = turn();
        let changed = points.changed(&before, &after).unwrap();
        assert_eq!(
            names(&changed),
            ["kept.txt", "mine.txt", "old.txt", "src/new.txt"]
        );
        let counts = changed[0].counts.unwrap();
        assert_eq!((counts.added, counts.removed), (1, 0));
        let patch = points.patch(&before, &after, &changed).unwrap();
        assert!(patch.contains("+the agent's") && !patch.contains("+the user's"));
        let one = points.patch(&before, &after, &changed[..1]).unwrap();
        assert!(one.contains("kept.txt") && !one.contains("new.txt"));
        let written = dir.path().join(".git/objects");
        let count = || fs::read_dir(&written).unwrap().count();
        let objects = count();
        points.take(dir.path()).unwrap();
        assert_eq!(count(), objects, "nothing goes to the user's repository");
    }

    #[test]
    fn a_turn_is_undone_and_done_again() {
        let (dir, points, [before, after]) = turn();
        let files = points.changed(&before, &after).unwrap();
        let root = dir.path();
        let staged = crate::status(root).unwrap();
        assert_eq!(
            points.undo(&before, &after, &files, false).unwrap(),
            Undone::All
        );
        assert_eq!(read(root, "kept.txt").unwrap(), "the user's\n");
        assert_eq!(read(root, "mine.txt").unwrap(), "not in git\n");
        assert!(read(root, "old.txt").is_some(), "removed by the turn");
        assert!(!root.join("src").exists(), "made by the turn");

        assert_eq!(
            points.undo(&after, &before, &files, false).unwrap(),
            Undone::All
        );
        assert_eq!(read(root, "kept.txt").unwrap(), "the user's\nthe agent's\n");
        assert_eq!(read(root, "old.txt"), None);
        assert_eq!(crate::status(root).unwrap().changes, staged.changes);
    }

    #[test]
    fn a_file_changed_since_is_asked_about() {
        let (dir, points, [before, after]) = turn();
        let files = points.changed(&before, &after).unwrap();
        let root = dir.path();
        fs::write(root.join("kept.txt"), "by hand\n").unwrap();
        fs::write(root.join("other.txt"), "beside it\n").unwrap();
        let since = Undone::ChangedSince(vec!["kept.txt".into()]);
        assert_eq!(points.undo(&before, &after, &files, false).unwrap(), since);
        assert_eq!(read(root, "kept.txt").unwrap(), "by hand\n");
        assert!(root.join("src/new.txt").exists(), "nothing was touched");

        fs::remove_file(root.join("src/new.txt")).unwrap();
        assert_eq!(
            points.undo(&before, &after, &files, true).unwrap(),
            Undone::All
        );
        assert_eq!(read(root, "kept.txt").unwrap(), "the user's\n");
        assert_eq!(read(root, "other.txt").unwrap(), "beside it\n");
    }

    #[test]
    fn a_file_left_out_stays_as_it_is() {
        let (dir, points, [before, after]) = turn();
        let files = points.changed(&before, &after).unwrap();
        let undone = points.undo(&before, &after, &files[1..], false).unwrap();
        assert_eq!(undone, Undone::All);
        let kept = read(dir.path(), "kept.txt").unwrap();
        assert_eq!(kept, "the user's\nthe agent's\n");
        assert_eq!(read(dir.path(), "mine.txt").unwrap(), "not in git\n");
    }

    #[test]
    fn another_branch_is_no_work_of_the_turn() {
        let (dir, points, [before, after]) = turn();
        let files = points.changed(&before, &after).unwrap();
        crate::tests::run(dir.path(), &["switch", "-q", "-c", "other"]);
        let later = points.take(dir.path()).unwrap();
        assert!(after.left_branch(&later) && !before.left_branch(&after));
        assert!(points.undo(&before, &after, &files, false).is_err());
    }
}
