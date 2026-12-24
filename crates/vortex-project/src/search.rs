//! Finding text in the project's files.

use std::{
    io::Read as _,
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// Larger files are mostly data, and slow to look through.
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// A NUL this early means the file is not text.
const SNIFF_BYTES: u64 = 8 * 1024;
/// Enough to go through by eye; the rest are counted as left out.
pub const MAX_HITS: usize = 2000;
/// A minified line can be very long; the part around the match is enough.
const MAX_SHOWN: usize = 200;
const BEFORE_MATCH: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// As listed, relative to the project.
    pub path: PathBuf,
    /// From 0.
    pub line: u32,
    /// The line, or the part of it around the match.
    pub text: String,
    /// Where in the whole line the first match starts, in bytes.
    pub column: usize,
    /// Where the matches are in `text`, in bytes.
    pub matches: Vec<Range<usize>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// A line each.
    pub hits: Vec<Hit>,
    /// The matches on those lines.
    pub matches: usize,
    /// Text files too large to look through.
    pub skipped: Vec<PathBuf>,
    /// More matched than `MAX_HITS`.
    pub truncated: bool,
}

/// Every line of `files` under `root` that holds `query`; stops early when
/// `cancelled` is set.
pub fn search(
    root: &Path,
    files: &[PathBuf],
    query: &str,
    match_case: bool,
    cancelled: &AtomicBool,
) -> Found {
    let mut found = Found::default();
    if query.is_empty() {
        return found;
    }
    let needle = if match_case {
        query.to_owned()
    } else {
        query.to_lowercase()
    };
    for path in files {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        let text = match read_text(&root.join(path)) {
            Contents::Text(text) => text,
            Contents::TooLarge => {
                found.skipped.push(path.clone());
                continue;
            }
            Contents::Other => continue,
        };
        for (line, content) in (0..).zip(text.lines()) {
            let matches = find(content, &needle, match_case);
            if matches.is_empty() {
                continue;
            }
            if found.hits.len() == MAX_HITS {
                found.truncated = true;
                return found;
            }
            found.matches += matches.len();
            found.hits.push(hit(path, line, content, &matches));
        }
    }
    found
}

enum Contents {
    Text(String),
    /// Text, but past `MAX_FILE_BYTES`.
    TooLarge,
    /// Not text, or not to be read.
    Other,
}

fn read_text(path: &Path) -> Contents {
    read(path).unwrap_or(Contents::Other)
}

fn read(path: &Path) -> std::io::Result<Contents> {
    let mut file = std::fs::File::open(path)?;
    let large = file.metadata()?.len() > MAX_FILE_BYTES;
    let mut bytes = Vec::new();
    file.by_ref().take(SNIFF_BYTES).read_to_end(&mut bytes)?;
    if bytes.contains(&0) {
        return Ok(Contents::Other);
    }
    if large {
        return Ok(Contents::TooLarge);
    }
    file.take(MAX_FILE_BYTES).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    // Not part of the text, as in the editor, which counts from after it.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    Ok(Contents::Text(text.to_owned()))
}

/// Where `needle` is in `line`, each time, in bytes of `line`.
fn find(line: &str, needle: &str, match_case: bool) -> Vec<Range<usize>> {
    if match_case {
        let starts = line.match_indices(needle).map(|(start, _)| start);
        return starts.map(|start| start..start + needle.len()).collect();
    }
    // Lowercasing can change a character's length, so the match is mapped
    // back through the characters it came from.
    let mut lowered = String::with_capacity(line.len());
    let mut origins = Vec::with_capacity(line.len());
    for (at, character) in line.char_indices() {
        for low in character.to_lowercase() {
            lowered.push(low);
            origins.extend(std::iter::repeat_n(at, low.len_utf8()));
        }
    }
    let starts = lowered.match_indices(needle).map(|(start, _)| start);
    starts
        .map(|start| {
            let from = origins[start];
            let to = origins.get(start + needle.len()).copied();
            from..to.unwrap_or(line.len()).max(from + 1).min(line.len())
        })
        .collect()
}

/// The line at `line` with its `matches`, of which there is one.
fn hit(path: &Path, line: u32, content: &str, matches: &[Range<usize>]) -> Hit {
    let Range { start, end } = matches[0].clone();
    let from = if content.len() > MAX_SHOWN {
        boundary(content, start.saturating_sub(BEFORE_MATCH))
    } else {
        0
    };
    let to = boundary(content, (from + MAX_SHOWN).max(end)).max(end);
    let shown = &content[from..to];
    let trimmed = shown.trim_start();
    let cut = from + (shown.len() - trimmed.len());
    let text = trimmed.trim_end();
    let inside = |found: &Range<usize>| {
        let start = found.start.saturating_sub(cut);
        let end = found.end.saturating_sub(cut).min(text.len());
        (start < end).then_some(start..end)
    };
    Hit {
        path: path.to_path_buf(),
        line,
        column: start,
        text: text.to_owned(),
        matches: matches.iter().filter_map(inside).collect(),
    }
}

/// The nearest character boundary at or before `at`.
fn boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(range: Range<usize>) -> Vec<Range<usize>> {
        std::iter::once(range).collect()
    }

    #[test]
    fn lines_with_the_text_are_found_in_text_files_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("a.rs"),
            "fn main() {\n    Vortex::start();\n}\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("b.bin"), b"vortex\0").unwrap();
        let files = [PathBuf::from("a.rs"), PathBuf::from("b.bin")];
        let never = AtomicBool::new(false);
        let found = search(dir.path(), &files, "vortex", false, &never);
        assert_eq!(found.hits.len(), 1);
        let hit = &found.hits[0];
        assert_eq!((hit.line, hit.text.as_str()), (1, "Vortex::start();"));
        assert_eq!(&hit.text[hit.matches[0].clone()], "Vortex");
        assert_eq!(hit.column, 4, "in the whole line");
        let exact = search(dir.path(), &files, "vortex", true, &never);
        assert_eq!(exact.hits, []);
    }

    #[test]
    fn every_match_counts_and_a_file_not_looked_through_is_named() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.ts"), "id id\nx\nID\n").unwrap();
        let big = "id\n".repeat(1024 * 1024);
        std::fs::write(dir.path().join("big.ts"), &big).unwrap();
        std::fs::write(dir.path().join("big.bin"), format!("\0{big}")).unwrap();
        let files = ["a.ts", "big.ts", "big.bin"].map(PathBuf::from);
        let found = search(dir.path(), &files, "id", false, &AtomicBool::new(false));
        assert_eq!((found.hits.len(), found.matches), (2, 3));
        assert_eq!(found.hits[0].matches, [0..2, 3..5]);
        assert_eq!(found.skipped, [PathBuf::from("big.ts")], "text only");
    }

    #[test]
    fn case_is_ignored_across_letters_that_change_length() {
        assert_eq!(find("İstanbul ışık", "ışık", false), one(10..17));
        assert_eq!(find("aİb", "b", false), one(3..4));
    }

    #[test]
    fn a_long_line_is_shown_around_the_match() {
        let line = format!("{}needle{}", "x".repeat(500), "y".repeat(500));
        let hit = hit(Path::new("f"), 0, &line, std::slice::from_ref(&(500..506)));
        assert!(hit.text.len() <= MAX_SHOWN + 10);
        assert_eq!(&hit.text[hit.matches[0].clone()], "needle");
    }
}
