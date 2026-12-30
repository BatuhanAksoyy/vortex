//! What the user hears when a merge or a push does not go through, and the
//! worktrees kept for their work.

use std::fs;

use crate::tests::{repository, run};

#[test]
fn a_merge_that_clashes_names_the_file() {
    let dir = repository();
    let root = dir.path();
    fs::write(root.join("Türkçe ışık.txt"), "one\n").expect("write");
    crate::commit_paths(root, "Add a", &[]).expect("commit");
    let into = tempfile::tempdir().expect("temp dir");
    let path = into.path().join("clash");
    let (worktree, _) = crate::create_worktree(root, &path, "clash", None).expect("create");
    for (folder, text) in [(root, "main\n"), (path.as_path(), "work\n")] {
        fs::write(folder.join("Türkçe ışık.txt"), text).expect("write");
        crate::commit_paths(folder, "Change a", &[]).expect("commit");
    }
    let error = crate::merge_worktree(&worktree).expect_err("both changed it");
    let said = error.to_string();
    assert!(said.contains(" in Türkçe ışık.txt, so"), "{said}");
    let status = crate::status(root).expect("status");
    assert!(status.changes.is_empty(), "undone: {status:?}");
}

#[test]
fn the_worktrees_vortex_made_are_listed_but_not_the_one_asked_from() {
    let dir = repository();
    let root = dir.path();
    let into = tempfile::tempdir().expect("temp dir");
    let path = into.path().join("kept");
    crate::create_worktree(root, &path, "kept", None).expect("create");
    let kept = crate::kept_worktrees(root).expect("list");
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].0, "vortex/kept");
    assert!(kept[0].1.ends_with("kept"), "{kept:?}");
    let from_there = crate::kept_worktrees(&path).expect("list");
    assert_eq!(from_there.len(), 0, "{from_there:?}");
}

#[test]
fn a_push_behind_its_remote_says_so_in_a_sentence() {
    let dir = repository();
    let root = dir.path();
    fs::write(root.join("a.txt"), "one\n").expect("write");
    crate::commit_paths(root, "Add a", &[]).expect("commit");
    let elsewhere = tempfile::tempdir().expect("temp dir");
    let (remote, other) = (elsewhere.path().join("r.git"), elsewhere.path().join("o"));
    let (remote_at, other_at) = (remote.to_string_lossy(), other.to_string_lossy());
    run(root, &["init", "-q", "--bare", &remote_at]);
    run(root, &["remote", "add", "origin", &remote_at]);
    let branch = crate::status(root).expect("status").branch.expect("branch");
    crate::push(root, &branch, None, "origin").expect("push");
    run(root, &["clone", "-q", "-b", &branch, &remote_at, &other_at]);
    run(&other, &["commit", "-q", "--allow-empty", "-m", "Theirs"]);
    run(&other, &["push", "-q"]);
    run(root, &["commit", "-q", "--allow-empty", "-m", "Mine"]);
    let upstream = format!("origin/{branch}");
    let error = crate::push(root, &branch, Some(&upstream), "origin").expect_err("behind");
    assert_eq!(
        error.to_string(),
        format!("{upstream} has newer commits. Pull them first.")
    );
}

#[test]
fn a_renamed_file_is_committed_with_its_old_name() {
    let dir = repository();
    let root = dir.path();
    run(root, &["mv", "old.txt", "new.txt"]);
    fs::write(root.join("kept.txt"), "one\n").expect("write");
    let paths = ["new.txt", "old.txt"].map(str::to_owned);
    crate::commit_paths(root, "Rename", &paths).expect("commit");
    let left = crate::status(root).expect("status").changes;
    let left: Vec<_> = left.iter().map(|change| change.path.as_path()).collect();
    assert_eq!(left, [std::path::Path::new("kept.txt")]);
}

#[test]
fn a_merge_under_way_in_the_main_folder_is_left_alone() {
    let dir = repository();
    let root = dir.path();
    let into = tempfile::tempdir().expect("temp dir");
    let path = into.path().join("work");
    let (worktree, _) = crate::create_worktree(root, &path, "work", None).expect("create");
    run(root, &["switch", "-q", "-c", "side"]);
    fs::write(root.join("kept.txt"), "side\n").expect("write");
    crate::commit_paths(root, "Side", &[]).expect("commit");
    run(root, &["switch", "-q", "main"]);
    run(root, &["merge", "-q", "--no-ff", "--no-commit", "side"]);
    fs::write(root.join("kept.txt"), "resolved by hand\n").expect("write");
    let error = crate::merge_worktree(&worktree).expect_err("a merge is under way");
    assert!(error.to_string().starts_with("A merge is under way"));
    let status = crate::status(root).expect("status");
    assert_eq!(status.ongoing, Some(crate::Ongoing::Merge));
    let text = fs::read_to_string(root.join("kept.txt")).expect("read");
    assert_eq!(text, "resolved by hand\n");
}

#[test]
fn thousands_of_files_go_in_one_step() {
    let dir = repository();
    let root = dir.path();
    // Together longer than a command line may be.
    let folder = root.join("generated").join("long-".repeat(40));
    fs::create_dir_all(&folder).expect("create");
    for at in 0..12_000 {
        fs::write(folder.join(format!("{at}.txt")), "").expect("write");
    }
    let changes = || crate::status(root).expect("status").changes;
    let names = |changes: &[crate::Change]| -> Vec<String> {
        let names = changes
            .iter()
            .map(|change| vortex_sys::slashed(&change.path));
        names.collect()
    };
    crate::stage(root, &changes()).expect("stage");
    let staged = changes();
    assert!(
        staged
            .iter()
            .all(|change| change.area == crate::Area::Staged)
    );
    crate::unstage(root, &staged).expect("unstage");
    crate::commit_paths(root, "All", &names(&changes())).expect("commit");
    fs::remove_dir_all(&folder).expect("remove");
    let gone = changes();
    assert_eq!(gone.len(), 12_000);
    crate::discard(root, &gone).expect("discard");
    assert_eq!(changes(), []);
    fs::remove_dir_all(&folder).expect("remove");
    crate::commit_paths(root, "None", &names(&changes())).expect("commit");
    assert_eq!(changes(), []);
}
