use super::*;

fn finder(query: &Query) -> Finder {
    Finder::new(query).unwrap().unwrap()
}

fn plain(text: &str, match_case: bool) -> Finder {
    finder(&Query {
        text: text.into(),
        match_case,
        ..Query::default()
    })
}

fn one(range: Range<usize>) -> Vec<Range<usize>> {
    std::iter::once(range).collect()
}

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, Vec<PathBuf>) {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let paths = files.iter().map(|(path, _)| path.into()).collect();
    (dir, paths)
}

#[test]
fn lines_with_the_text_are_found_in_text_files_only() {
    let (dir, files) = project(&[
        ("a.rs", "fn main() {\n    Vortex::start();\n}\n"),
        ("b.bin", "vortex\0"),
    ]);
    let never = AtomicBool::new(false);
    let found = search(dir.path(), &files, &plain("vortex", false), &never);
    assert_eq!(found.hits.len(), 1);
    let hit = &found.hits[0];
    assert_eq!((hit.line, hit.text.as_str()), (1, "Vortex::start();"));
    assert_eq!(&hit.text[hit.matches[0].clone()], "Vortex");
    assert_eq!(hit.column, 4, "in the whole line");
    let exact = search(dir.path(), &files, &plain("vortex", true), &never);
    assert_eq!(exact.hits, []);
}

#[cfg(unix)]
#[test]
fn a_pipe_is_not_waited_for() {
    let (dir, mut files) = project(&[("a.txt", "vortex\n")]);
    let made = std::process::Command::new("mkfifo")
        .arg(dir.path().join("a.pipe"))
        .status();
    assert!(made.unwrap().success());
    files.insert(0, "a.pipe".into());
    let never = AtomicBool::new(false);
    let found = search(dir.path(), &files, &plain("vortex", false), &never);
    assert_eq!(found.hits.len(), 1);
}

#[test]
fn every_match_counts_and_a_file_not_looked_through_is_named() {
    let big = "id\n".repeat(1024 * 1024);
    let (dir, files) = project(&[
        ("a.ts", "id id\nx\nID\n"),
        ("big.ts", &big),
        ("big.bin", &format!("\0{big}")),
    ]);
    let never = AtomicBool::new(false);
    let found = search(dir.path(), &files, &plain("id", false), &never);
    assert_eq!((found.hits.len(), found.matches), (2, 3));
    assert_eq!(found.hits[0].matches, [0..2, 3..5]);
    assert_eq!(found.skipped, [PathBuf::from("big.ts")], "text only");
}

#[test]
fn case_is_ignored_across_letters_that_change_length() {
    assert_eq!(plain("ışık", false).find("İstanbul ışık"), one(10..17));
    assert_eq!(plain("b", false).find("aİb"), one(3..4));
    assert_eq!(plain("a.b(", false).find("axb( A.B("), one(5..9));
}

#[test]
fn whole_words_and_patterns_are_found() {
    let word = finder(&Query {
        text: "$id".into(),
        whole_word: true,
        ..Query::default()
    });
    assert_eq!(word.find("$id $ids a$id"), one(0..3));
    let pattern = |text: &str| Query {
        text: text.into(),
        pattern: true,
        ..Query::default()
    };
    assert_eq!(finder(&pattern(r"^\w+")).find("let x"), one(0..3));
    assert_eq!(
        finder(&pattern("x*")).find("axx"),
        one(1..3),
        "no empty ones"
    );
    let refused = Finder::new(&pattern("a(")).unwrap_err().to_string();
    assert_eq!(refused, "Not a valid pattern: unclosed group");
}

#[test]
fn only_the_files_asked_for_are_looked_in() {
    let (dir, files) = project(&[
        ("src/a.ts", "id"),
        ("src/a.test.ts", "id"),
        ("docs/a.md", "id"),
    ]);
    let found = |only: &str| {
        let finder = finder(&Query {
            text: "id".into(),
            only: only.into(),
            ..Query::default()
        });
        let found = search(dir.path(), &files, &finder, &AtomicBool::new(false));
        let paths = found.hits.iter().map(|hit| vortex_sys::slashed(&hit.path));
        paths.collect::<Vec<_>>()
    };
    assert_eq!(found("src/**, !*.test.ts"), ["src/a.ts"]);
    assert_eq!(found("src"), ["src/a.ts", "src/a.test.ts"]);
    assert_eq!(found("!docs"), ["src/a.ts", "src/a.test.ts"]);
    assert_eq!(found("*.md"), ["docs/a.md"]);
}

#[test]
fn matches_are_replaced_and_put_back() {
    let (dir, files) = project(&[("a.ts", "note(1)\r\nx\r\n"), ("b.ts", "Note(2)")]);
    let finder = finder(&Query {
        text: r"note\((\d)\)".into(),
        pattern: true,
        ..Query::default()
    });
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    let (replaced, all) = replace(dir.path(), &files, &finder, "memo$1st");
    all.unwrap();
    assert_eq!(read("a.ts"), "memo1st\r\nx\r\n");
    assert_eq!(read("b.ts"), "memo2st");
    std::fs::write(dir.path().join("b.ts"), "mine").unwrap();
    assert_eq!(undo(dir.path(), &replaced), [PathBuf::from("b.ts")]);
    assert_eq!(read("a.ts"), "note(1)\r\nx\r\n");
    assert_eq!(read("b.ts"), "mine");
    assert_eq!(plain("a", true).replace_in("a$1", "$1"), "$1$1", "as it is");
}

#[test]
fn a_long_line_is_shown_around_the_match() {
    let line = format!("{}needle{}", "x".repeat(500), "y".repeat(500));
    let hit = hit(Path::new("f"), 0, &line, std::slice::from_ref(&(500..506)));
    assert!(hit.text.len() <= MAX_SHOWN + 10);
    assert_eq!(&hit.text[hit.matches[0].clone()], "needle");
}

#[test]
fn the_end_of_a_line_is_found_in_a_file_with_windows_line_ends() {
    let (dir, files) = project(&[
        ("a.cs", "using System;\r\nint a;\r\n"),
        ("b.cs", "x;\r\n\n"),
    ]);
    let ends = finder(&Query {
        text: "a;$|x;$".into(),
        pattern: true,
        ..Query::default()
    });
    let never = AtomicBool::new(false);
    let found = search(dir.path(), &files, &ends, &never);
    let at: Vec<_> = found.hits.iter().map(|hit| hit.text.as_str()).collect();
    assert_eq!(at, ["int a;", "x;"]);
    let (done, written) = replace(dir.path(), &files, &ends, "z");
    written.unwrap();
    assert_eq!(done.len(), 2);
    let text = std::fs::read_to_string(dir.path().join("a.cs")).unwrap();
    assert_eq!(text, "using System;\r\nint z\r\n");
}
