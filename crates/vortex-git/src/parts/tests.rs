use std::fs;

use super::*;
use crate::{Area, diff, git, stage, status, tests::repository};

const OLD: &str = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\n";
const NEW: &str = "A\nb\nnew\nc\nd\ne\nf\ng\nh\ni\nj\nL\n";

/// A repository whose `kept.txt` went from `OLD` to `NEW`.
fn changed() -> tempfile::TempDir {
    let dir = repository();
    fs::write(dir.path().join("kept.txt"), OLD).expect("write");
    crate::commit_paths(dir.path(), "letters", &[]).expect("commit");
    fs::write(dir.path().join("kept.txt"), NEW).expect("write");
    dir
}

fn patch(root: &Path, area: Area) -> FilePatch {
    let changes = status(root).expect("status").changes;
    let change = changes.iter().find(|change| change.area == area);
    let text = diff(root, change.expect("changed")).expect("diff");
    FilePatch::parse(&text).expect("a patch")
}

fn staged(root: &Path) -> String {
    let output = git(root, &["show", ":kept.txt"], &[0]).expect("show");
    String::from_utf8(output.stdout).expect("text")
}

fn on_disk(root: &Path) -> String {
    fs::read_to_string(root.join("kept.txt")).expect("read")
}

fn spot(version: Version, line: usize) -> Spot {
    Spot { version, line }
}

#[test]
fn a_hunk_is_staged_and_unstaged_on_its_own() {
    let dir = changed();
    let root = dir.path();
    let hunks = patch(root, Area::Unstaged).hunks();
    assert_eq!(hunks, [spot(Version::Old, 1), spot(Version::Old, 11)]);
    let whole = patch(root, Area::Unstaged);
    apply_part(root, &whole, Part::Hunk(1), PartAct::Stage).expect("stage");
    assert_eq!(staged(root), "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nL\n");
    assert_eq!(on_disk(root), NEW);
    apply_part(
        root,
        &patch(root, Area::Staged),
        Part::Hunk(0),
        PartAct::Unstage,
    )
    .expect("unstage");
    assert_eq!(staged(root), OLD);
    // Read before, so it no longer fits once the file moved on.
    fs::write(root.join("kept.txt"), "else\n").expect("write");
    assert!(apply_part(root, &whole, Part::Hunk(0), PartAct::Discard).is_err());
    assert_eq!(on_disk(root), "else\n");
}

#[test]
fn some_lines_of_a_hunk_are_taken() {
    let dir = changed();
    let root = dir.path();
    let whole = patch(root, Area::Unstaged);
    let added = Part::Lines(spot(Version::New, 2), spot(Version::New, 3));
    assert_eq!(whole.count(added), 1);
    apply_part(root, &whole, added, PartAct::Stage).expect("stage");
    assert_eq!(staged(root), OLD.replace("b\n", "b\nnew\n"));
    let first = Part::Lines(spot(Version::Old, 1), spot(Version::New, 1));
    assert_eq!(whole.count(first), 2);
    let whole = patch(root, Area::Unstaged);
    apply_part(root, &whole, first, PartAct::Discard).expect("discard");
    assert_eq!(on_disk(root), NEW.replace("A\n", "a\n"));
    let context = Part::Lines(spot(Version::New, 5), spot(Version::New, 6));
    assert_eq!(whole.count(context), 0);
    assert!(apply_part(root, &whole, context, PartAct::Discard).is_err());
}

#[test]
fn a_file_without_a_last_line_break_stays_whole() {
    let dir = repository();
    let root = dir.path();
    fs::write(root.join("kept.txt"), "a\nb").expect("write");
    crate::commit_paths(root, "no end", &[]).expect("commit");
    fs::write(root.join("kept.txt"), "a\nb\nc\n").expect("write");
    let whole = patch(root, Area::Unstaged);
    let last = Part::Lines(spot(Version::New, 3), spot(Version::New, 3));
    assert!(
        apply_part(root, &whole, last, PartAct::Stage).is_err(),
        "`c` cannot follow a line that has no end"
    );
    apply_part(root, &whole, Part::Hunk(0), PartAct::Stage).expect("stage");
    assert_eq!(staged(root), "a\nb\nc\n");
}

#[test]
fn line_ends_and_odd_names_are_kept() {
    let dir = repository();
    let root = dir.path();
    let file = root.join("naïve name.txt");
    fs::write(&file, "a\r\nb\r\n").expect("write");
    crate::commit_paths(root, "windows", &[]).expect("commit");
    fs::write(&file, "a\r\nB\r\n").expect("write");
    let whole = patch(root, Area::Unstaged);
    apply_part(root, &whole, Part::Hunk(0), PartAct::Discard).expect("discard");
    assert_eq!(fs::read_to_string(&file).expect("read"), "a\r\nb\r\n");
}

#[test]
fn a_change_of_the_whole_file_is_not_taken_apart() {
    let dir = repository();
    let root = dir.path();
    fs::write(root.join("new.txt"), "a\n").expect("write");
    fs::remove_file(root.join("old.txt")).expect("remove");
    fs::write(root.join("kept.txt"), b"one\nt\xffo\n").expect("write");
    let changes = status(root).expect("status").changes;
    assert_eq!(changes.len(), 3);
    for change in &changes {
        let text = diff(root, change).expect("diff");
        assert_eq!(FilePatch::parse(&text), None, "{change:?}");
    }
    discard(root, &changes[..2]).expect("discard");
    let left = status(root).expect("status").changes;
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(on_disk(root), "one\ntwo\n");
    stage(root, &left).expect("stage");
}

#[test]
fn a_long_change_is_read_in_a_moment() {
    let lines = "+line\n".repeat(200_000);
    let patch = format!("--- a/a\n+++ b/a\n@@ -0,0 +1,200000 @@\n{lines}");
    let begun = std::time::Instant::now();
    let read = FilePatch::parse(&patch).expect("read");
    assert!(begun.elapsed() < std::time::Duration::from_secs(10));
    let whole = Part::Lines(spot(Version::New, 1), spot(Version::New, 200_000));
    assert_eq!(read.count(whole), 200_000);
}
