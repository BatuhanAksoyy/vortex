//! Finding text in the project's files.

use std::{
    borrow::Cow,
    io::Read as _,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context as _, anyhow};
use ignore::overrides::{Override, OverrideBuilder};
use regex::{Regex, RegexBuilder};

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

/// What to look for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub match_case: bool,
    pub whole_word: bool,
    /// Whether `text` is a regular expression.
    pub pattern: bool,
    /// The files to look in, as globs with commas between them: `src/**`,
    /// or `!*.test.ts` to leave some out. Empty for all.
    pub only: String,
}

/// A [`Query`] made ready.
#[derive(Debug)]
pub struct Finder {
    regex: Regex,
    only: Override,
    /// Whether what replaces a match may name its groups, as `$1` does.
    pattern: bool,
}

impl Finder {
    /// `None` when nothing is looked for.
    ///
    /// # Errors
    /// When the pattern or one of the globs is none.
    pub fn new(query: &Query) -> anyhow::Result<Option<Self>> {
        if query.text.is_empty() {
            return Ok(None);
        }
        let text = if query.pattern {
            query.text.clone()
        } else {
            regex::escape(&query.text)
        };
        let text = if query.whole_word {
            // Holds also where the text itself starts or ends with a sign.
            format!(r"\b{{start-half}}(?:{text})\b{{end-half}}")
        } else {
            text
        };
        let regex = RegexBuilder::new(&text)
            .case_insensitive(!query.match_case)
            .multi_line(true)
            // The whole text is looked through before its lines are, and
            // there `$` would else not match before `\r\n`.
            .crlf(true)
            .build()
            .map_err(|error| anyhow!("Not a valid pattern: {}", reason(&error)))?;
        Ok(Some(Self {
            regex,
            only: only(&query.only)?,
            pattern: query.pattern,
        }))
    }

    /// Whether the file at `path`, as the project lists it, is looked in.
    fn looks_in(&self, path: &Path) -> bool {
        !self.only.matched(path, false).is_ignore()
    }

    /// Where the matches are in `line`, in bytes.
    fn find(&self, line: &str) -> Vec<Range<usize>> {
        let found = self.regex.find_iter(line).map(|found| found.range());
        found.filter(|range| !range.is_empty()).collect()
    }

    /// Where the matches are in `line`, each with what `with` makes of it.
    #[must_use]
    pub fn replacements(&self, line: &str, with: &str) -> Vec<(Range<usize>, String)> {
        let with = self.written(with);
        let matches = self.regex.captures_iter(line).filter_map(|found| {
            let mut replaced = String::new();
            if self.pattern {
                found.expand(&with, &mut replaced);
            } else {
                replaced.push_str(&with);
            }
            let range = found.get(0)?.range();
            (!range.is_empty()).then_some((range, replaced))
        });
        matches.collect()
    }

    /// `with` as the library reads it.
    fn written<'a>(&self, with: &'a str) -> Cow<'a, str> {
        if self.pattern {
            groups(with)
        } else {
            Cow::Borrowed(with)
        }
    }

    /// `line` with every match replaced by `with`.
    fn replace_in(&self, line: &str, with: &str) -> String {
        let mut replaced = String::with_capacity(line.len());
        let mut from = 0;
        for (range, with) in self.replacements(line, with) {
            replaced.push_str(&line[from..range.start]);
            replaced.push_str(&with);
            from = range.end;
        }
        replaced.push_str(&line[from..]);
        replaced
    }

    /// `text` with every match replaced, line by line, as they are found.
    fn replace(&self, text: &str, with: &str) -> String {
        text.split_inclusive('\n')
            .fold(String::with_capacity(text.len()), |mut replaced, whole| {
                let line = whole.trim_end_matches(['\n', '\r']);
                replaced.push_str(&self.replace_in(line, with));
                replaced.push_str(&whole[line.len()..]);
                replaced
            })
    }
}

/// The last line of what the regex library says, which is the reason alone.
fn reason(error: &regex::Error) -> String {
    let said = error.to_string();
    let last = said.lines().last().unwrap_or(&said);
    last.trim_start_matches("error: ").to_owned()
}

/// `$1x` as `${1}x`: the library would look for a group named `1x`.
fn groups(with: &str) -> Cow<'_, str> {
    static NUMBER: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\$(\d+)").ok());
    match NUMBER.as_ref() {
        Some(number) => number.replace_all(with, "$${$1}"),
        None => Cow::Borrowed(with),
    }
}

fn only(globs: &str) -> anyhow::Result<Override> {
    let mut only = OverrideBuilder::new("");
    for glob in globs.split(',').map(str::trim).filter(|it| !it.is_empty()) {
        // A folder's name stands for all in it.
        let inside = format!("{}/**", glob.trim_end_matches('/'));
        for glob in [glob, &inside] {
            only.add(glob)
                .map_err(|_| anyhow!("`{glob}` names no files"))?;
        }
    }
    only.build().context("cannot read which files to look in")
}

/// Every line of `files` under `root` that `finder` finds; stops early when
/// `cancelled` is set.
pub fn search(root: &Path, files: &[PathBuf], finder: &Finder, cancelled: &AtomicBool) -> Found {
    let mut found = Found::default();
    for path in files.iter().filter(|path| finder.looks_in(path)) {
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
        // Most files hold none, which this tells faster than line by line.
        if finder.regex.is_match(&text) && !add_lines(&mut found, path, &text, finder) {
            return found;
        }
    }
    found
}

/// Whether there is room for more.
fn add_lines(found: &mut Found, path: &Path, text: &str, finder: &Finder) -> bool {
    for (line, content) in (0..).zip(text.lines()) {
        let matches = finder.find(content);
        if matches.is_empty() {
            continue;
        }
        if found.hits.len() == MAX_HITS {
            found.truncated = true;
            return false;
        }
        found.matches += matches.len();
        found.hits.push(hit(path, line, content, &matches));
    }
    true
}

/// A file whose matches were replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replaced {
    pub path: PathBuf,
    before: String,
    after: String,
}

/// Replaces what `finder` finds in `files` under `root` by `with`. A file
/// that is not all text in UTF-8 stays as it is.
///
/// # Errors
/// When a file cannot be written; those before it are in the list.
pub fn replace(
    root: &Path,
    files: &[PathBuf],
    finder: &Finder,
    with: &str,
) -> (Vec<Replaced>, anyhow::Result<()>) {
    let mut done = Vec::new();
    for path in files {
        let Ok(before) = std::fs::read_to_string(root.join(path)) else {
            continue;
        };
        let after = finder.replace(&before, with);
        if after == before {
            continue;
        }
        if let Err(error) = std::fs::write(root.join(path), &after) {
            let told = anyhow!("cannot write {}: {error}", vortex_sys::slashed(path));
            return (done, Err(told));
        }
        done.push(Replaced {
            path: path.clone(),
            before,
            after,
        });
    }
    (done, Ok(()))
}

/// Puts the files back as they were before [`replace`], but for those
/// changed since, which are returned.
#[must_use]
pub fn undo(root: &Path, replaced: &[Replaced]) -> Vec<PathBuf> {
    let undone = |file: &Replaced| {
        let path = root.join(&file.path);
        let same = std::fs::read_to_string(&path).is_ok_and(|now| now == file.after);
        same && std::fs::write(&path, &file.before).is_ok()
    };
    let left = replaced.iter().filter(|file| !undone(file));
    left.map(|file| file.path.clone()).collect()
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
    // Opening a pipe waits for someone to write to it.
    let about = std::fs::metadata(path)?;
    if !about.is_file() {
        return Ok(Contents::Other);
    }
    let mut file = std::fs::File::open(path)?;
    let large = about.len() > MAX_FILE_BYTES;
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
mod tests;
