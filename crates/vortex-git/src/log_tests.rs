use crate::tests::{repository, run};

#[test]
fn the_log_lists_commits_and_shows_what_each_changed() {
    let dir = repository();
    let root = dir.path();
    let commits = crate::log(root, 10).expect("log");
    let first = commits.last().expect("a commit");
    let patch = crate::show(root, &first.id).expect("show");
    assert!(patch.contains("+++ b/kept.txt"), "{patch}");
    assert_eq!(first.email, "v@example.com");
    assert!(!first.date.is_empty(), "the commit has a date to show");
    let stat = crate::stat(root, &first.id).expect("stat");
    assert_eq!(
        stat,
        crate::Stat {
            files: 2,
            added: 3,
            removed: 0
        }
    );
    let empty = tempfile::tempdir().expect("temp dir");
    run(empty.path(), &["init", "-q"]);
    assert_eq!(crate::log(empty.path(), 10).expect("log"), []);
}
