//! Why a folder's repository could not be read, as far as it can be told
//! from what git said.

use std::{
    io,
    path::{Path, PathBuf},
};

use crate::git;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The folder is in no repository.
    NoRepository,
    /// There is a `.git` in this folder that git cannot read.
    Broken(PathBuf),
    /// Another user owns the folder, so git does not read it until told
    /// that this path is safe.
    NotTrusted(String),
    /// The program itself is missing.
    NoGit,
    Other,
}

impl Trouble {
    /// What `error` means, from reading the repository of `project`, a
    /// folder that is there.
    #[must_use]
    pub fn of(error: &anyhow::Error, project: &Path) -> Self {
        let missing = |cause: &(dyn std::error::Error + 'static)| {
            let cause = cause.downcast_ref::<io::Error>();
            cause.is_some_and(|cause| cause.kind() == io::ErrorKind::NotFound)
        };
        if error.chain().any(missing) {
            return Self::NoGit;
        }
        let said = format!("{error:#}");
        if let Some(path) = distrusted(&said) {
            return Self::NotTrusted(path);
        }
        if said.contains("not a git repository") {
            let mut folders = project.ancestors();
            let holding = folders.find(|folder| folder.join(".git").exists());
            return holding.map_or(Self::NoRepository, |folder| {
                Self::Broken(folder.to_path_buf())
            });
        }
        Self::Other
    }
}

/// The path that `git config --global --add safe.directory <path>` in
/// git's answer names.
fn distrusted(said: &str) -> Option<String> {
    let line = said.lines().find(|line| line.contains("safe.directory "))?;
    let (_, path) = line.split_once("safe.directory ")?;
    let path = path.trim();
    let bare = path.strip_prefix('\'').and_then(|it| it.strip_suffix('\''));
    Some(bare.unwrap_or(path).to_owned())
}

/// Tells git, for this user everywhere, that the repository at `path` is
/// safe to read though another user owns it.
///
/// # Errors
/// When `git` cannot run, or its settings cannot be written.
pub fn trust(folder: &Path, path: &str) -> anyhow::Result<()> {
    let args = ["config", "--global", "--add", "safe.directory", path];
    git(folder, &args, &[0]).map(drop)
}

/// How far below a folder its repositories are looked for.
const DEPTH: usize = 2;
/// With more, each reading would take too long.
const MOST: usize = 12;

/// The repositories in the folders below `folder`, by their paths from it;
/// not those inside another one.
#[must_use]
pub fn repositories_below(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    look_below(folder, Path::new(""), DEPTH, &mut found);
    found.sort();
    found.truncate(MOST);
    found
}

fn look_below(top: &Path, at: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(top.join(at)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        // Links are not followed, which could go around in a circle.
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        let skipped = name.to_string_lossy().starts_with('.') || name == "node_modules";
        if !folder || skipped {
            continue;
        }
        let path = at.join(name);
        if top.join(&path).join(".git").exists() {
            found.push(path);
        } else if depth > 1 {
            look_below(top, &path, depth - 1, found);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{status, tests::run};

    fn trouble(folder: &Path) -> Trouble {
        Trouble::of(&status(folder).expect_err("cannot be read"), folder)
    }

    #[test]
    fn a_folder_without_a_repository_differs_from_a_broken_one() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path();
        assert_eq!(trouble(root), Trouble::NoRepository);
        run(root, &["init", "-q"]);
        fs::remove_file(root.join(".git/HEAD")).expect("remove");
        let below = root.join("src");
        fs::create_dir(&below).expect("mkdir");
        assert_eq!(trouble(&below), Trouble::Broken(root.to_path_buf()));
    }

    #[test]
    fn what_git_says_is_told_apart() {
        let of = |said: &str| Trouble::of(&anyhow::anyhow!("{said}"), Path::new("/nowhere"));
        let distrust = "fatal: detected dubious ownership in repository at '/w/a b'\n\
                        To add an exception for this directory, call:\n\n\
                        \tgit config --global --add safe.directory '/w/a b'";
        assert_eq!(of(distrust), Trouble::NotTrusted("/w/a b".to_owned()));
        assert_eq!(of("fatal: index file corrupt"), Trouble::Other);
        let missing = anyhow::Error::from(io::Error::from(io::ErrorKind::NotFound));
        let missing = missing.context("cannot run git");
        assert_eq!(Trouble::of(&missing, Path::new("/")), Trouble::NoGit);
    }

    #[test]
    fn repositories_are_found_below_a_folder() {
        let dir = tempfile::tempdir().expect("temp dir");
        for path in [
            "web",
            "servers/api",
            "servers/api/inner",
            "a/b/deep",
            "node_modules/x",
        ] {
            let folder = dir.path().join(path);
            fs::create_dir_all(&folder).expect("mkdir");
            run(&folder, &["init", "-q"]);
        }
        fs::create_dir(dir.path().join("docs")).expect("mkdir");
        let found = repositories_below(dir.path());
        assert_eq!(found, ["servers/api", "web"].map(PathBuf::from));
    }
}
