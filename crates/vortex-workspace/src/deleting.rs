//! What deleting stored conversations does, and how it is asked about.

use std::path::Path;

use vortex_agent::Deletion;
use vortex_chat::Backends;

/// What would delete conversation `id` of the harness `agent`, held in
/// `folder`; `None` when the harness does not.
pub fn deletion(backends: &Backends, agent: &str, folder: &Path, id: &str) -> Option<Deletion> {
    let mut backends = backends.iter();
    let backend = backends.find(|backend| backend.name() == agent)?;
    backend.delete_session(folder, id)
}

pub async fn delete(deletion: Deletion) -> anyhow::Result<()> {
    match deletion {
        Deletion::Files(files) => files
            .iter()
            .try_for_each(|file| vortex_project::trash(file)),
        Deletion::ForGood(deleted) => deleted.await,
    }
}

/// What deleting means and the button that says yes, where `restored`
/// conversations can be had back and `lost` ones cannot; `in_worktree` when
/// one is held in a worktree.
pub fn meaning(restored: usize, lost: usize, in_worktree: bool) -> (String, &'static str) {
    let (mut what, verb) = match (restored, lost) {
        (1, 0) => (
            "It moves to the trash, where you can restore it from.".to_owned(),
            "Move to trash",
        ),
        (_, 0) => (
            "They move to the trash, where you can restore them from.".to_owned(),
            "Move to trash",
        ),
        (0, _) => (
            "This is for good and cannot be undone.".to_owned(),
            "Delete",
        ),
        _ => (
            format!("Can be restored from the trash: {restored}. Gone for good: {lost}."),
            "Delete",
        ),
    };
    if in_worktree {
        what.push_str(" Worktrees and the changes in them stay.");
    }
    (what, verb)
}

#[cfg(test)]
mod tests {
    use super::meaning;

    #[test]
    fn the_question_says_what_can_be_had_back() {
        let trashed = "It moves to the trash, where you can restore it from.";
        assert_eq!(meaning(1, 0, false), (trashed.to_owned(), "Move to trash"));
        let (what, verb) = meaning(2, 1, true);
        assert_eq!(verb, "Delete");
        assert_eq!(
            what,
            "Can be restored from the trash: 2. Gone for good: 1. Worktrees and the changes in \
             them stay."
        );
    }
}
