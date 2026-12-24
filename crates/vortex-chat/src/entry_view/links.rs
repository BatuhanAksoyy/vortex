//! Markdown file links belong in the chat's project editor. Every markdown
//! view in the chat takes this handler: without one a relative path goes to
//! the system as a URL, which macOS refuses with error -50. It also gives
//! every code block its copy button.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    StyleRefinement, WeakEntity,
    component::{
        ActiveTheme as _,
        clipboard::Clipboard,
        h_flex,
        text::{TextView, TextViewStyle},
    },
    px,
};
use percent_encoding::percent_decode_str;

use crate::{chat_view::ChatView, scale::ScaledText as _};

pub(crate) fn handle(text: TextView, view: &WeakEntity<ChatView>) -> TextView {
    let view = view.clone();
    copyable_code(text).on_link_click(move |target, _, _, cx| match link_target(target) {
        LinkTarget::File(path) => {
            let _ = view.update(cx, |view, cx| {
                let path = resolve(view.cwd(), &path);
                view.open_file(path, cx);
            });
        }
        LinkTarget::Web => cx.open_url(target),
        LinkTarget::Nothing => {}
    })
}

/// Each code block with its language and a copy button in a line over it,
/// as the block alone names only the language there.
fn copyable_code(text: TextView) -> TextView {
    let under_the_line = StyleRefinement::default().pt(px(32.));
    text.style(TextViewStyle::default().code_block(under_the_line))
        .code_block_actions(|block, _, cx| {
            let lang = block.lang().filter(|lang| !lang.is_empty());
            h_flex()
                .gap_1()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .children(lang)
                .child(
                    Clipboard::new("copy-code")
                        .tooltip("Copy")
                        .value(block.code()),
                )
        })
}

/// Where a Markdown link leads.
#[derive(Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// A local file, as written: relative paths are left to the caller.
    File(PathBuf),
    /// Anything the system opens by its scheme: `https:`, `mailto:`, ….
    Web,
    /// An anchor in the same text, or a `file:` link to another machine.
    Nothing,
}

/// What clicking the link `target` should open.
#[must_use]
pub fn link_target(target: &str) -> LinkTarget {
    if let Some(path) = local_path(target) {
        LinkTarget::File(path)
    } else if has_scheme(target) && !target.starts_with("file:") {
        LinkTarget::Web
    } else {
        LinkTarget::Nothing
    }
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
    fn only_addresses_with_a_scheme_go_to_the_system() {
        assert_eq!(link_target("https://example.com"), LinkTarget::Web);
        assert_eq!(link_target("mailto:a@example.com"), LinkTarget::Web);
        assert_eq!(
            link_target("docs/a.md"),
            LinkTarget::File(PathBuf::from("docs/a.md"))
        );
        assert_eq!(
            link_target("src/main.rs:12"),
            LinkTarget::File(PathBuf::from("src/main.rs:12"))
        );
        assert_eq!(link_target("#usage"), LinkTarget::Nothing);
        assert_eq!(link_target("file://server/a.rs"), LinkTarget::Nothing);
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
