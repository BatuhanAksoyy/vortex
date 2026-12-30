//! What a Markdown link names: a file, and a line of it, or an address.

use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;

/// Where a Markdown link leads.
#[derive(Debug, PartialEq, Eq)]
pub enum LinkTarget {
    File(FileLink),
    /// Anything the system opens by its scheme: `https:`, `mailto:`, ….
    Web,
    /// An anchor in the same text, or a `file:` link to another machine.
    Nothing,
}

/// A local file as a link names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileLink {
    path: PathBuf,
    /// The line after a `#L`, from 1.
    line: Option<u32>,
    heading: Option<String>,
}

impl FileLink {
    /// The heading after a `#`, as links name it.
    #[must_use]
    pub fn heading(&self) -> Option<&str> {
        self.heading.as_deref()
    }

    /// The file, relative to `root` unless it names one whole, and the line
    /// to show, from 0.
    #[must_use]
    pub fn under(&self, root: &Path) -> (PathBuf, Option<u32>) {
        let from_zero = |line: Option<u32>| line.map(|line| line.saturating_sub(1));
        let joined = root.join(&self.path);
        if joined.exists() {
            return (joined, from_zero(self.line));
        }
        // Agents often write `:line` or `:line:column` after the name.
        match self.path.to_str().and_then(without_line) {
            Some((name, line)) => (root.join(name), from_zero(Some(line))),
            None => (joined, from_zero(self.line)),
        }
    }
}

/// `src/a.rs` and 30 of `src/a.rs:30` and `src/a.rs:30:5`.
fn without_line(path: &str) -> Option<(&str, u32)> {
    let (name, last) = path.rsplit_once(':')?;
    let last = last.parse().ok()?;
    let with_column = name
        .rsplit_once(':')
        .and_then(|(name, line)| Some((name, line.parse().ok()?)));
    Some(with_column.unwrap_or((name, last)))
}

/// 30 of `L30`, `L30-L42` and `L30C5`.
fn line_of(anchor: &str) -> Option<u32> {
    let line = anchor.strip_prefix('L')?;
    let end = line.find(|c: char| !c.is_ascii_digit());
    line[..end.unwrap_or(line.len())].parse().ok()
}

/// What clicking the link `target` should open.
#[must_use]
pub fn link_target(target: &str) -> LinkTarget {
    if let Some(link) = local_file(target) {
        LinkTarget::File(link)
    } else if has_scheme(target) && !target.starts_with("file:") {
        LinkTarget::Web
    } else {
        LinkTarget::Nothing
    }
}

/// `anchor` as it reads: a browser's address bar gives letters such as `ı`
/// as percent codes.
#[must_use]
pub fn decoded(anchor: &str) -> String {
    percent_decode_str(anchor).decode_utf8_lossy().into_owned()
}

fn local_file(target: &str) -> Option<FileLink> {
    let path = if let Some(uri) = target.strip_prefix("file://") {
        let path = uri.strip_prefix("localhost").unwrap_or(uri);
        path.starts_with('/').then_some(path)?
    } else {
        let path = Path::new(target);
        if target.starts_with("//")
            || (!path.is_absolute() && has_scheme(target) && !source_reference(target))
        {
            return None;
        }
        target
    };
    let (path, anchor) = path.split_once('#').unwrap_or((path, ""));
    let line = line_of(anchor);
    let heading = (line.is_none() && !anchor.is_empty()).then(|| decoded(anchor));
    let path = percent_decode_str(path).decode_utf8().ok()?;
    if path.is_empty() {
        return None;
    }
    let path: &str = &path;
    #[cfg(windows)]
    let path = path
        .strip_prefix('/')
        .filter(|p| Path::new(p).is_absolute())
        .unwrap_or(path);
    Some(FileLink {
        path: PathBuf::from(path),
        line,
        heading,
    })
}

fn has_scheme(target: &str) -> bool {
    target.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    })
}

fn source_reference(target: &str) -> bool {
    target
        .rsplit_once(':')
        .is_some_and(|(path, line)| !path.contains("://") && line.parse::<u32>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, line: Option<u32>) -> FileLink {
        FileLink {
            path: path.into(),
            line,
            heading: None,
        }
    }

    #[test]
    fn markdown_targets_distinguish_local_paths_from_urls() {
        assert_eq!(
            local_file("file:///tmp/a%20b.rs#L7"),
            Some(file("/tmp/a b.rs", Some(7)))
        );
        assert_eq!(local_file("src/main.rs"), Some(file("src/main.rs", None)));
        assert_eq!(local_file("https://example.com/a.rs"), None);
        assert_eq!(local_file("file://server/a.rs"), None);
        assert_eq!(local_file("#section"), None);
    }

    #[test]
    fn only_addresses_with_a_scheme_go_to_the_system() {
        assert_eq!(link_target("https://example.com"), LinkTarget::Web);
        assert_eq!(link_target("mailto:a@example.com"), LinkTarget::Web);
        assert_eq!(
            link_target("docs/a.md"),
            LinkTarget::File(file("docs/a.md", None))
        );
        assert_eq!(
            link_target("src/main.rs:12"),
            LinkTarget::File(file("src/main.rs:12", None))
        );
        assert_eq!(link_target("#usage"), LinkTarget::Nothing);
        assert_eq!(link_target("file://server/a.rs"), LinkTarget::Nothing);
    }

    #[test]
    fn a_line_named_with_the_file_is_gone_to() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        std::fs::write(root.join("main.rs"), "").unwrap();
        let opens = |target: &str| {
            let (path, line) = local_file(target).unwrap().under(root);
            assert_eq!(path, root.join("main.rs"), "{target}");
            line
        };
        for target in [
            "main.rs:22:3",
            "main.rs:22",
            "main.rs#L22",
            "main.rs#L22-L30",
        ] {
            assert_eq!(opens(target), Some(21), "{target}");
        }
        assert_eq!(opens("main.rs"), None);
        assert_eq!(opens("main.rs#usage"), None);
    }
}
