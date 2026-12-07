//! Markdown file links belong in the chat's project editor.

use std::path::{Path, PathBuf};

use gpui_kit::{WeakEntity, component::text::TextView};
use percent_encoding::percent_decode_str;

use crate::chat_view::ChatView;

pub(super) fn handle(text: TextView, view: &WeakEntity<ChatView>) -> TextView {
    let view = view.clone();
    text.on_link_click(move |target, _, _, cx| {
        if let Some(path) = local_path(target) {
            let _ = view.update(cx, |view, cx| {
                let path = resolve(view.cwd(), &path);
                view.open_file(path, cx);
            });
        } else if has_scheme(target) && !target.starts_with("file:") {
            cx.open_url(target);
        }
    })
}

fn local_path(target: &str) -> Option<PathBuf> {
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
    let path = path.split_once('#').map_or(path, |(path, _)| path);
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
    Some(PathBuf::from(path))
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

fn resolve(root: &Path, path: &Path) -> PathBuf {
    let joined = root.join(path);
    if joined.exists() {
        return joined;
    }
    // Codex often appends :line or :line:column to source references.
    let Some((name, suffix)) = path.to_str().and_then(|path| path.rsplit_once(':')) else {
        return joined;
    };
    if suffix.parse::<u32>().is_err() {
        return joined;
    }
    let name = match name.rsplit_once(':') {
        Some((name, line)) if line.parse::<u32>().is_ok() => name,
        _ => name,
    };
    root.join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_targets_distinguish_local_paths_from_urls() {
        assert_eq!(
            local_path("file:///tmp/a%20b.rs#L7"),
            Some(PathBuf::from("/tmp/a b.rs"))
        );
        assert_eq!(
            local_path("src/main.rs"),
            Some(PathBuf::from("src/main.rs"))
        );
        assert_eq!(local_path("https://example.com/a.rs"), None);
        assert_eq!(local_path("file://server/a.rs"), None);
        assert_eq!(local_path("#section"), None);
    }

    #[test]
    fn source_references_open_the_file() {
        let project = tempfile::tempdir().unwrap();
        let file = project.path().join("main.rs");
        std::fs::write(&file, "").unwrap();
        assert_eq!(resolve(project.path(), Path::new("main.rs:22:3")), file);
        assert_eq!(resolve(project.path(), Path::new("main.rs:22")), file);
    }
}
