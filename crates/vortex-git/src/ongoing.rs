//! What git stopped in the middle of, until the user goes on or takes it
//! back.

use std::path::Path;

use crate::{git, git_with};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ongoing {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

impl Ongoing {
    /// Told by the files git leaves in its folder meanwhile.
    pub(crate) fn of(git_dir: &Path) -> Option<Self> {
        let there = |name: &str| git_dir.join(name).exists();
        // A rebase makes the others' files too as it goes.
        if there("rebase-merge") || there("rebase-apply") {
            Some(Self::Rebase)
        } else if there("MERGE_HEAD") {
            Some(Self::Merge)
        } else if there("CHERRY_PICK_HEAD") {
            Some(Self::CherryPick)
        } else if there("REVERT_HEAD") {
            Some(Self::Revert)
        } else {
            None
        }
    }

    pub(crate) const fn command(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
        }
    }

    /// Whether it goes on by git itself, not by a commit the user makes.
    #[must_use]
    pub const fn goes_on_by_itself(self) -> bool {
        matches!(self, Self::Rebase)
    }
}

/// Takes back what git is in the middle of, with what was resolved in it.
///
/// # Errors
/// When `git` cannot run or fails.
pub fn abort(root: &Path, ongoing: Ongoing) -> anyhow::Result<()> {
    git(root, &[ongoing.command(), "--abort"], &[0]).map(drop)
}

/// Goes on with what is staged, keeping the messages as they are.
///
/// # Errors
/// When it stops at the next conflict, or `git` cannot run or fails.
pub fn go_on(root: &Path, ongoing: Ongoing) -> anyhow::Result<()> {
    let args = [ongoing.command(), "--continue"];
    git_with(root, &args, &[0], &[("GIT_EDITOR", "true")]).map(drop)
}

/// The message git has ready for the commit that ends a merge, a pick or a
/// revert, without its comments.
#[must_use]
pub fn prepared_message(root: &Path) -> Option<String> {
    let path = crate::line_of(root, &["rev-parse", "--git-path", "MERGE_MSG"]).ok()?;
    let text = std::fs::read_to_string(root.join(vortex_sys::native(&path))).ok()?;
    let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
    let text = lines.join("\n").trim().to_owned();
    (!text.is_empty()).then_some(text)
}
