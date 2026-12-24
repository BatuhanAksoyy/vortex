//! How a file is indented: as its `.editorconfig` says, as its lines are, or
//! as its kind has to be.

use std::path::Path;

use ignore::overrides::OverrideBuilder;

use crate::language::language_for_path;

/// The most spaces a level of indentation is taken to be.
const WIDEST: usize = 8;
/// The lines looked at.
const LINES: usize = 500;

/// What a level of indentation is written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indent {
    Tab,
    Spaces(usize),
}

/// How the file at `path`, holding `text`, is indented; `None` when nothing
/// says and the user's own setting stands.
#[must_use]
pub fn indent_for(path: &Path, text: &str) -> Option<Indent> {
    from_editorconfig(path)
        .or_else(|| of_text(text))
        .or_else(|| match language_for_path(path) {
            Some("make" | "go") => Some(Indent::Tab),
            _ => None,
        })
}

/// What most of the lines that go a level deeper than the one before do.
fn of_text(text: &str) -> Option<Indent> {
    let mut tabs = 0;
    let mut widths = [0; WIDEST + 1];
    let mut before = 0;
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    for line in lines.take(LINES) {
        if line.starts_with('\t') {
            tabs += 1;
            before = 0;
            continue;
        }
        let spaces = line.len() - line.trim_start_matches(' ').len();
        // A single space more continues a comment: ` * …`.
        let deeper = spaces.saturating_sub(before);
        if (2..=WIDEST).contains(&deeper) {
            widths[deeper] += 1;
        }
        before = spaces;
    }
    // The narrower of two as frequent: twice as deep happens as well.
    let (width, count) = (2..=WIDEST)
        .map(|width| (width, widths[width]))
        .rev()
        .max_by_key(|(_, count)| *count)?;
    match (tabs, count) {
        (0, 0) => None,
        _ if tabs >= count => Some(Indent::Tab),
        _ => Some(Indent::Spaces(width)),
    }
}

/// What the nearest `.editorconfig` files say, up to the one marked as the
/// topmost.
fn from_editorconfig(path: &Path) -> Option<Indent> {
    let mut said = Said::default();
    for folder in path.parent()?.ancestors() {
        let Ok(text) = std::fs::read_to_string(folder.join(".editorconfig")) else {
            continue;
        };
        // The nearer file's word stands over that of one further up.
        let (further, is_root) = Said::of(&text, folder, path);
        said = Said {
            style: said.style.or(further.style),
            size: said.size.or(further.size),
        };
        if is_root {
            break;
        }
    }
    match said.style.as_deref() {
        Some("tab") => Some(Indent::Tab),
        Some("space") => said.size.map(Indent::Spaces),
        _ => None,
    }
}

#[derive(Default)]
struct Said {
    style: Option<String>,
    size: Option<usize>,
}

impl Said {
    /// What `text`, the `.editorconfig` of `folder`, says of the file at
    /// `path`, and whether none further up counts.
    fn of(text: &str, folder: &Path, path: &Path) -> (Self, bool) {
        let mut said = Self::default();
        let mut is_root = false;
        // Before the first section stands what is of the file itself.
        let mut section = None;
        for line in text.lines().map(str::trim) {
            if let Some(glob) = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
            {
                section = Some(matches(glob, folder, path));
                continue;
            }
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let (name, value) = (name.trim().to_lowercase(), value.trim().to_lowercase());
            match (section, name.as_str()) {
                (None, "root") => is_root = value == "true",
                (Some(true), "indent_style") => said.style = Some(value),
                (Some(true), "indent_size") => said.size = value.parse().ok().or(said.size),
                _ => {}
            }
        }
        (said, is_root)
    }
}

fn matches(glob: &str, folder: &Path, path: &Path) -> bool {
    let mut globs = OverrideBuilder::new(folder);
    let globs = globs.add(glob).and_then(|globs| globs.build());
    globs.is_ok_and(|globs| globs.matched(path, false).is_whitelist())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_indented_as_its_lines_are() {
        assert_eq!(of_text("a:\n\techo\n"), Some(Indent::Tab));
        assert_eq!(
            of_text("if (a) {\n  b();\n  if (c) {\n    d();\n  }\n}\n"),
            Some(Indent::Spaces(2))
        );
        assert_eq!(
            of_text("def a():\n    if b:\n        c\n"),
            Some(Indent::Spaces(4))
        );
        assert_eq!(of_text("/**\n * One\n * Two\n */\n"), None);
        assert_eq!(of_text("one\ntwo\n"), None);
    }

    #[test]
    fn its_kind_and_editorconfig_have_a_say_too() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("web");
        std::fs::create_dir(&inner).unwrap();
        let file = inner.join("a.js");
        assert_eq!(
            indent_for(&dir.path().join("main.go"), ""),
            Some(Indent::Tab)
        );
        assert_eq!(indent_for(&file, ""), None);
        let outer = "root = true\n[*]\nindent_style = space\nindent_size = 4\n[Makefile]\nindent_style = tab\n";
        std::fs::write(dir.path().join(".editorconfig"), outer).unwrap();
        std::fs::write(
            inner.join(".editorconfig"),
            "[*.{js,ts}]\nindent_size = 2\n",
        )
        .unwrap();
        assert_eq!(indent_for(&file, "a\n\tb"), Some(Indent::Spaces(2)));
        assert_eq!(indent_for(&inner.join("a.py"), ""), Some(Indent::Spaces(4)));
        assert_eq!(indent_for(&inner.join("Makefile"), ""), Some(Indent::Tab));
    }
}
