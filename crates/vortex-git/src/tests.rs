use std::{fs, path::Path, path::PathBuf, process::Command};

use super::{Area, Change, Counts, Kind, counts, diff, status, status::parse};

pub(crate) fn run(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=Vortex", "-c", "user.email=v@example.com"])
        .args(args)
        .current_dir(root)
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?}");
}

/// A repository on `main` with `kept.txt` and `old.txt` committed, with
/// an author of its own for the commits Vortex makes in it.
pub(crate) fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    run(dir.path(), &["init", "-q", "-b", "main"]);
    run(dir.path(), &["config", "user.name", "Vortex"]);
    run(dir.path(), &["config", "user.email", "v@example.com"]);
    fs::write(dir.path().join("kept.txt"), "one\ntwo\n").expect("write");
    fs::write(dir.path().join("old.txt"), "moved\n").expect("write");
    run(dir.path(), &["add", "."]);
    run(dir.path(), &["commit", "-q", "-m", "start"]);
    dir
}

fn change(path: &str, area: Area, kind: Kind) -> Change {
    Change {
        path: PathBuf::from(path),
        original: None,
        area,
        kind,
    }
}

#[test]
fn reads_the_branch_in_its_forms() {
    let branch = |line: &str| parse(&format!("## {line}\0")).branch;
    assert_eq!(
        branch("main...origin/main [ahead 1]").as_deref(),
        Some("main")
    );
    assert_eq!(branch("feature/x").as_deref(), Some("feature/x"));
    assert_eq!(branch("No commits yet on main").as_deref(), Some("main"));
    assert_eq!(branch("HEAD (no branch)"), None);
}

#[test]
fn a_file_staged_and_changed_again_shows_in_both_areas() {
    let status = parse("MM src/lib.rs\0?? new.txt\0UU both.txt\0");
    assert_eq!(
        status.changes,
        [
            change("src/lib.rs", Area::Staged, Kind::Modified),
            change("src/lib.rs", Area::Unstaged, Kind::Modified),
            change("new.txt", Area::Untracked, Kind::Untracked),
            change("both.txt", Area::Conflicted, Kind::Conflicted),
        ]
    );
}

#[test]
fn a_rename_keeps_where_it_came_from() {
    let status = parse("R  new name.txt\0old.txt\0 M kept.txt\0");
    assert_eq!(status.changes.len(), 2);
    assert_eq!(status.changes[0].path, PathBuf::from("new name.txt"));
    assert_eq!(status.changes[0].original, Some(PathBuf::from("old.txt")));
    assert_eq!(status.changes[0].kind, Kind::Renamed);
    assert_eq!(
        status.changes[1],
        change("kept.txt", Area::Unstaged, Kind::Modified)
    );
}

#[test]
fn reads_a_real_repository_and_its_diffs() {
    let dir = repository();
    let root = dir.path();
    fs::write(root.join("kept.txt"), "one\nthree\n").expect("write");
    fs::write(root.join("ünïcode.txt"), "fresh\n").expect("write");
    run(root, &["mv", "old.txt", "new.txt"]);

    let found = status(root).expect("status");
    assert_eq!(found.branch.as_deref(), Some("main"));
    let kept = change("kept.txt", Area::Unstaged, Kind::Modified);
    assert!(found.changes.contains(&kept), "{found:?}");
    let untracked = change("ünïcode.txt", Area::Untracked, Kind::Untracked);
    assert!(found.changes.contains(&untracked), "{found:?}");
    let renamed = found
        .changes
        .iter()
        .find(|change| change.kind == Kind::Renamed)
        .expect("the rename");

    let patch = diff(&found.root, &kept).expect("diff");
    assert!(
        patch.contains("-two") && patch.contains("+three"),
        "{patch}"
    );
    let patch = diff(&found.root, &untracked).expect("diff");
    assert!(patch.contains("+fresh"), "{patch}");
    let patch = diff(&found.root, renamed).expect("diff");
    assert!(patch.contains("rename from old.txt"), "{patch}");
}

#[test]
fn a_folder_outside_a_repository_is_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert!(status(dir.path()).is_err());
}

#[test]
fn reads_how_far_the_branch_is_from_its_upstream() {
    let read = parse("## main...origin/main [ahead 12, behind 3]\0");
    assert_eq!((read.ahead, read.behind), (12, 3));
    let read = parse("## main...origin/main\0");
    assert_eq!((read.ahead, read.behind), (0, 0));
}

#[test]
fn counts_lines_past_renames_and_binary_files() {
    let found = counts::parse("1\t2\ta b.rs\0-\t-\tlogo.png\x000\t4\t\0old.rs\0new.rs\0");
    let count = |added, removed| Counts { added, removed };
    assert_eq!(
        found,
        [
            (PathBuf::from("a b.rs"), count(1, 2)),
            (PathBuf::from("new.rs"), count(0, 4)),
        ]
    );
}

#[test]
fn a_project_below_the_repositorys_top_reads_the_same_changes() {
    let dir = repository();
    let project = dir.path().join("app/src");
    fs::create_dir_all(&project).expect("mkdir");
    fs::write(project.join("[x].rs"), "one\ntwo\n").expect("write");
    fs::write(dir.path().join("kept.txt"), "one\n").expect("write");

    let found = status(&project).expect("status");
    let new = change("app/src/[x].rs", Area::Untracked, Kind::Untracked);
    assert!(found.changes.contains(&new), "{found:?}");
    assert_eq!(
        found.counts(&new),
        Some(Counts {
            added: 2,
            removed: 0
        })
    );
    let kept = change("kept.txt", Area::Unstaged, Kind::Modified);
    assert_eq!(
        found.counts(&kept),
        Some(Counts {
            added: 0,
            removed: 1
        })
    );
    assert!(diff(&found.root, &kept).expect("diff").contains("-two"));
    let marks = found.marks();
    assert_eq!(marks.get(Path::new("[x].rs")), Some(&Kind::Untracked));
    assert!(!marks.contains_key(Path::new("kept.txt")), "{marks:?}");
}

#[test]
fn folders_are_marked_by_what_they_hold() {
    let marks = parse(" M src/a.rs\0?? src/new.rs\0?? docs/x.md\0").marks();
    assert_eq!(marks.get(Path::new("src")), Some(&Kind::Modified));
    assert_eq!(marks.get(Path::new("docs")), Some(&Kind::Untracked));
    assert_eq!(marks.get(Path::new("src/new.rs")), Some(&Kind::Untracked));
}

#[test]
fn a_conflict_shows_its_diff_against_the_current_branch() {
    let dir = repository();
    let root = dir.path();
    run(root, &["checkout", "-q", "-b", "other"]);
    fs::write(root.join("kept.txt"), "theirs\n").expect("write");
    run(root, &["commit", "-qam", "theirs"]);
    run(root, &["checkout", "-q", "main"]);
    fs::write(root.join("kept.txt"), "ours\n").expect("write");
    run(root, &["commit", "-qam", "ours"]);
    let merge = Command::new("git")
        .args(["-c", "user.name=K", "-c", "user.email=k@example.com"])
        .args(["merge", "-q", "other"])
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(!merge.status.success(), "the merge conflicts");

    let found = status(root).expect("status");
    let both = change("kept.txt", Area::Conflicted, Kind::Conflicted);
    assert_eq!(found.changes, std::slice::from_ref(&both));
    assert!(diff(&found.root, &both).expect("diff").contains("+theirs"));
}

#[test]
fn reads_a_files_text_in_the_last_commit() {
    let dir = repository();
    let path = dir.path().join("kept.txt");
    let committed = fs::read_to_string(&path).expect("read");
    fs::write(&path, "changed\n").expect("write");
    assert_eq!(crate::base_text(&path), Some(committed));
    assert_eq!(crate::base_text(&dir.path().join("none.txt")), None);
    let marked = dir.path().join("marked.txt");
    std::fs::write(&marked, "\u{feff}one\n").unwrap();
    run(dir.path(), &["add", "."]);
    run(dir.path(), &["commit", "-qm", "marked"]);
    assert_eq!(crate::base_text(&marked).as_deref(), Some("one\n"));
}

#[test]
fn stages_unstages_and_commits() {
    let dir = repository();
    let root = dir.path();
    run(root, &["config", "user.name", "Vortex"]);
    run(root, &["config", "user.email", "v@example.com"]);
    fs::write(root.join("kept.txt"), "one\n").expect("write");
    fs::remove_file(root.join("old.txt")).expect("remove");
    fs::write(root.join("new.txt"), "new\n").expect("write");
    let areas = || -> Vec<(String, Area)> {
        let status = status(root).expect("status");
        let mut areas: Vec<_> = status
            .changes
            .iter()
            .map(|c| (c.path.to_string_lossy().into_owned(), c.area))
            .collect();
        areas.sort();
        areas
    };
    let changes = status(root).expect("status").changes;
    super::stage(root, &changes).expect("stage");
    let staged = |path: &str| (path.to_owned(), Area::Staged);
    assert_eq!(
        areas(),
        [staged("kept.txt"), staged("new.txt"), staged("old.txt")]
    );

    let new = change("new.txt", Area::Staged, Kind::Added);
    super::unstage(root, &[new]).expect("unstage");
    assert!(areas().contains(&("new.txt".to_owned(), Area::Untracked)));

    let id = super::commit(root, "Trim kept\n\n# Why\nBecause.\n").expect("commit");
    let log = super::log(root, 1).expect("log");
    assert_eq!(log[0].id, id);
    assert_eq!(log[0].subject, "Trim kept");
    assert_eq!(log[0].body, "# Why\nBecause.", "as it was written");
    assert_eq!(areas(), [("new.txt".to_owned(), Area::Untracked)]);
}

#[test]
fn a_commit_with_nothing_staged_says_why_it_failed() {
    let dir = repository();
    let error = super::commit(dir.path(), "Nothing").expect_err("nothing staged");
    assert!(error.to_string().contains("nothing"), "{error}");
}

#[test]
fn unstages_before_the_first_commit() {
    let dir = tempfile::tempdir().expect("temp dir");
    run(dir.path(), &["init", "-q", "-b", "main"]);
    fs::write(dir.path().join("a.txt"), "a\n").expect("write");
    run(dir.path(), &["add", "."]);
    let staged = change("a.txt", Area::Staged, Kind::Added);
    super::unstage(dir.path(), &[staged]).expect("unstage");
    let status = status(dir.path()).expect("status");
    assert_eq!(status.changes[0].area, Area::Untracked);
}

#[test]
fn creates_and_switches_branches_keeping_changes() {
    let dir = repository();
    let root = dir.path();
    fs::write(root.join("kept.txt"), "edited\n").expect("write");
    super::create_branch(root, "feature/x").expect("create");
    let names = |root| -> Vec<(String, bool)> {
        let branches = super::branches(root).expect("branches");
        branches.into_iter().map(|b| (b.name, b.current)).collect()
    };
    assert!(names(root).contains(&("feature/x".to_owned(), true)));
    super::switch(root, "main").expect("switch");
    assert!(names(root).contains(&("main".to_owned(), true)));
    assert_eq!(
        fs::read_to_string(root.join("kept.txt")).expect("read"),
        "edited\n"
    );
    assert!(super::create_branch(root, "main").is_err(), "taken");
    assert!(super::create_branch(root, "-x").is_err());
    assert!(super::switch(root, "nowhere").is_err());
}

#[test]
fn commits_only_the_paths_asked_for() {
    let dir = repository();
    let root = dir.path();
    fs::write(root.join("kept.txt"), "edited\n").expect("write");
    fs::write(root.join("new.txt"), "new\n").expect("write");
    super::commit_paths(root, "Add new", &["new.txt".to_owned()]).expect("commit");
    let status = super::status(root).expect("status");
    let left: Vec<_> = status.changes.iter().map(|c| c.path.clone()).collect();
    assert_eq!(left, [std::path::PathBuf::from("kept.txt")]);
    super::commit_paths(root, "Edit kept", &[]).expect("commit all");
    assert_eq!(super::status(root).expect("status").changes, []);
    assert!(super::commit_paths(root, "Nothing", &[]).is_err());
}

#[test]
fn pushes_and_then_tracks_the_branch() {
    let dir = repository();
    let root = dir.path();
    let remote = tempfile::tempdir().expect("temp dir");
    run(remote.path(), &["init", "-q", "--bare"]);
    let url = remote.path().to_string_lossy().into_owned();
    run(root, &["remote", "add", "origin", &url]);
    super::push(root, "main", None, "origin").expect("first push");
    let status = super::status(root).expect("status");
    assert_eq!(status.upstream.as_deref(), Some("origin/main"));
    fs::write(root.join("kept.txt"), "edited\n").expect("write");
    super::commit_paths(root, "Edit", &[]).expect("commit");
    assert_eq!(super::status(root).expect("status").ahead, 1);
    super::push(root, "main", Some("origin/main"), "origin").expect("push");
    assert_eq!(super::status(root).expect("status").ahead, 0);
}

#[test]
fn a_worktree_merges_into_its_base_and_goes() {
    let dir = repository();
    let root = dir.path();
    let into = tempfile::tempdir().expect("temp dir");
    let path = into.path().join("one");
    let (worktree, folder) = super::create_worktree(root, &path, "one", None).expect("create");
    assert_eq!(
        (worktree.branch.as_str(), worktree.base.as_str()),
        ("vortex/one", "main")
    );
    assert_eq!(folder, path.join(""));
    let found = super::worktree_of(&path)
        .expect("read")
        .expect("a Vortex worktree");
    assert_eq!(found.branch, "vortex/one");
    assert_eq!(found.main.canonicalize().ok(), root.canonicalize().ok());
    assert_eq!(
        super::worktree_of(root).expect("read"),
        None,
        "the main checkout"
    );
    fs::write(path.join("new.txt"), "new\n").expect("write");
    assert!(
        super::merge_worktree(&found).is_err(),
        "changes not committed"
    );
    super::commit_paths(&path, "Add new", &[]).expect("commit");
    super::merge_worktree(&found).expect("merge");
    assert!(root.join("new.txt").exists(), "merged");
    assert!(!path.exists(), "the worktree is gone");
    let branches = super::branches(root).expect("branches");
    assert_eq!(branches.len(), 1, "and its branch");
}

#[test]
fn a_discarded_worktree_takes_its_work_along() {
    let dir = repository();
    let root = dir.path();
    let into = tempfile::tempdir().expect("temp dir");
    let path = into.path().join("two");
    let (worktree, _) = super::create_worktree(root, &path, "two", None).expect("create");
    fs::write(path.join("new.txt"), "new\n").expect("write");
    let main = super::main_checkout_of(&path).expect("made from it");
    assert_eq!(main.canonicalize().ok(), root.canonicalize().ok());
    assert_eq!(super::main_checkout_of(root), None, "the checkout itself");
    super::discard_worktree(&worktree).expect("discard");
    assert!(!path.exists());
    assert_eq!(super::branches(root).expect("branches").len(), 1);
}

#[test]
fn only_an_unused_worktree_goes_unasked() {
    let dir = repository();
    let into = tempfile::tempdir().expect("temp dir");
    let path = into.path().join("three");
    let (worktree, _) = super::create_worktree(dir.path(), &path, "three", None).expect("create");
    fs::write(path.join("new.txt"), "new\n").expect("write");
    assert!(
        !super::remove_unused_worktree(&worktree).expect("check"),
        "a new file"
    );
    super::commit_paths(&path, "Add new", &[]).expect("commit");
    assert!(
        !super::remove_unused_worktree(&worktree).expect("check"),
        "a commit"
    );
    run(&path, &["reset", "-q", "--hard", "main"]);
    assert!(super::remove_unused_worktree(&worktree).expect("remove"));
    assert!(!path.exists());
    assert_eq!(super::branches(dir.path()).expect("branches").len(), 1);
}
