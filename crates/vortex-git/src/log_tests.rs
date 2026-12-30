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

#[test]
fn a_users_wish_to_see_signatures_does_not_get_in_the_way() {
    let dir = repository();
    let root = dir.path();
    // Stands in for gpg, which writes about each signed commit.
    let gpg = root.join("gpg.sh");
    std::fs::write(&gpg, "#!/bin/sh\necho checked >&2\n").expect("write");
    run(root, &["config", "gpg.program", &gpg.to_string_lossy()]);
    run(root, &["config", "log.showSignature", "true"]);
    let raw = std::process::Command::new("git")
        .args(["cat-file", "commit", "HEAD"])
        .current_dir(root)
        .output()
        .expect("git");
    let raw = String::from_utf8_lossy(&raw.stdout).into_owned();
    let signature = "gpgsig -----BEGIN PGP SIGNATURE-----\n \n -----END PGP SIGNATURE-----\n\n";
    let signed = raw.replacen("\n\n", &format!("\n{signature}"), 1);
    let args = ["hash-object", "-t", "commit", "-w", "--stdin"];
    let id = crate::write::git_fed(root, &args, signed.as_bytes()).expect("write");
    let id = String::from_utf8_lossy(&id.stdout).trim().to_owned();
    run(root, &["update-ref", "HEAD", &id]);
    let commits = crate::log(root, 10).expect("log");
    assert_eq!(commits[0].id, id);
    let patch = crate::show(root, &id).expect("show");
    assert!(patch.starts_with("diff --git"), "{patch}");
    assert_eq!(crate::stat(root, &id).expect("stat").files, 2);
}
