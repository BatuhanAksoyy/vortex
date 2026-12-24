//! Files shown as what they are rather than as text: pictures, and Markdown
//! rendered beside its source.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, ImageSource, ScrollHandle, SharedString, SharedUri, TestSupportExt,
    Window,
    component::{
        ActiveTheme as _,
        diff::DiffState,
        text::{FrontmatterPlugin, MarkdownExtensions, TextView, TextViewState},
    },
    div, retain_all,
};
use vortex_chat::{LinkTarget, link_target};

use super::{
    OpenLink,
    document::{Document, View},
};

/// The widest a rendered line runs, for reading.
const MARKDOWN_MAX_WIDTH_REMS: f32 = 48.;

#[derive(Clone)]
pub enum Kind {
    Text,
    Markdown,
    /// Text that draws a picture.
    Svg,
    /// Shown as a picture; never read or written as text.
    Image,
    /// Shown read-only with what could be read.
    NotUtf8,
    /// Nothing of it can be shown, for this reason.
    Unshown(SharedString),
    /// Two files, by what differs between them.
    Compared(Entity<DiffState>),
}

impl Kind {
    pub fn of(path: Option<&Path>) -> Self {
        let extension = path
            .and_then(Path::extension)
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff") => {
                Self::Image
            }
            Some("svg") => Self::Svg,
            Some("md" | "markdown") => Self::Markdown,
            _ => Self::Text,
        }
    }

    /// Whether it is read and written as text.
    pub fn is_text(&self) -> bool {
        matches!(self, Self::Text | Self::Markdown | Self::Svg)
    }

    pub fn is_picture(&self) -> bool {
        matches!(self, Self::Image | Self::Svg)
    }

    /// What it opens as.
    pub(super) fn first_view(&self) -> View {
        match self {
            Self::Svg => View::Rendered,
            _ => View::Text,
        }
    }
}

impl Document {
    /// Whether it shows as a picture now.
    pub(super) fn shows_picture(&self) -> bool {
        match self.kind {
            Kind::Image => true,
            Kind::Svg => matches!(self.view, View::Rendered),
            _ => false,
        }
    }

    /// Brings what a Markdown file reads as up to its text, while shown.
    pub(super) fn show_rendered(&self, cx: &mut Context<Self>) {
        if matches!((&self.kind, &self.view), (Kind::Markdown, View::Rendered)) {
            let text = self.text(cx).to_string();
            self.rendered
                .state
                .update(cx, |rendered, cx| rendered.set_text(&text, cx));
        }
    }

    /// Scrolls to the heading a link such as `#next-steps` names.
    fn go_to_heading(&self, anchor: &str, cx: &mut Context<Self>) {
        let text = self.text(cx).to_string();
        let Some(heading) = heading(&text, anchor) else {
            return;
        };
        self.rendered.state.update(cx, |rendered, cx| {
            let shown = rendered.rendered_text().range_for_source(heading);
            if let Some(shown) = shown
                && let Err(error) = rendered.reveal_range(shown, cx)
            {
                log::warn!("cannot go to a heading: {error}");
            }
        });
    }

    fn follow_link(&self, target: &str, cx: &mut Context<Self>) {
        if let Some(anchor) = target.strip_prefix('#') {
            self.go_to_heading(anchor, cx);
            return;
        }
        match link_target(target) {
            LinkTarget::File(file) => {
                let folder = self.path().and_then(Path::parent);
                let (path, line) = file.under(folder.unwrap_or(Path::new("")));
                cx.emit(OpenLink { path, line });
            }
            LinkTarget::Web => cx.open_url(target),
            LinkTarget::Nothing => {}
        }
    }
}

/// Where the words of the heading `anchor` names are in `text`.
fn heading(text: &str, anchor: &str) -> Option<std::ops::Range<usize>> {
    let mut at = 0;
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let trimmed = line.trim();
        fenced ^= trimmed.starts_with("```") || trimmed.starts_with("~~~");
        let words = trimmed.trim_start_matches('#').trim();
        if !fenced && trimmed.starts_with('#') && slug(words) == anchor.to_lowercase() {
            let start = start + line.find(words)?;
            return Some(start..start + words.len());
        }
    }
    None
}

/// The name GitHub gives a heading in links.
fn slug(words: &str) -> String {
    let kept = |c: &char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_');
    words
        .to_lowercase()
        .chars()
        .filter(kept)
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// A Markdown file as it reads, and how far it is scrolled.
pub(super) struct Rendered {
    pub state: Entity<TextViewState>,
    scroll: ScrollHandle,
}

impl Rendered {
    pub fn new(cx: &mut App) -> Self {
        Self {
            state: cx.new(|cx| TextViewState::markdown("", cx)),
            scroll: ScrollHandle::new(),
        }
    }
}

/// A document's text rendered, with images found beside the file it came
/// from. Links to local files open in the editor, relative to its folder.
pub fn markdown(
    rendered: &Rendered,
    path: Option<&Path>,
    cx: &mut Context<Document>,
) -> impl IntoElement + use<> {
    let images = path.and_then(Path::parent).map(Path::to_path_buf);
    let document = cx.weak_entity();
    let revealed = rendered.scroll.clone();
    let view = TextView::new(&rendered.state)
        .selectable(true)
        .markdown_extensions(MarkdownExtensions::default().frontmatter())
        .plugin(FrontmatterPlugin::new())
        .image_source(move |uri| image_source(uri, images.as_deref()))
        .on_reveal(move |line, _: &mut Window, _: &mut App| {
            let above = line.top() - revealed.bounds().top();
            let offset = revealed.offset();
            revealed.set_offset(gpui_kit::point(offset.x, offset.y - above));
        })
        .on_link_click(move |target, _, _, cx| {
            let _ = document.update(cx, |document, cx| document.follow_link(target, cx));
        });
    div()
        .image_cache(retain_all("editor-markdown-cache"))
        .id("editor-markdown")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&rendered.scroll)
        .child(
            div()
                .w_full()
                .max_w(gpui_kit::rems(MARKDOWN_MAX_WIDTH_REMS))
                .mx_auto()
                .px_6()
                .py_4()
                .child(view),
        )
}

/// A web address as it is; a path relative to the Markdown file's folder.
fn image_source(uri: &SharedUri, folder: Option<&Path>) -> ImageSource {
    let text = uri.to_string();
    if text.contains("://") || text.starts_with("data:") {
        return ImageSource::from(uri.clone());
    }
    let path = PathBuf::from(text.strip_prefix("file://").unwrap_or(&text));
    match folder {
        Some(folder) if path.is_relative() => ImageSource::from(folder.join(path)),
        _ => ImageSource::from(path),
    }
}

/// Says why a file shown with its unreadable bytes replaced takes no edits.
pub fn not_utf8(cx: &App) -> impl IntoElement {
    div()
        .id("editor-not-utf8")
        .test_support()
        .flex_none()
        .px_3()
        .py_1()
        .text_xs()
        .bg(cx.theme().muted)
        .text_color(cx.theme().muted_foreground)
        .child("This file is not UTF-8 text, so it is shown read-only.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_told_apart_by_extension() {
        let of = |name: &str| Kind::of(Some(Path::new(name)));
        assert!(matches!(of("logo.PNG"), Kind::Image));
        assert!(matches!(of("icon.svg"), Kind::Svg));
        assert!(matches!(of("README.md"), Kind::Markdown));
        assert!(matches!(of("main.rs"), Kind::Text));
        assert!(matches!(Kind::of(None), Kind::Text));
    }

    #[test]
    fn a_heading_is_found_by_its_name_in_links() {
        let text = "# Plan\n```\n# Next steps\n```\n## Next steps: v2.0!\n";
        let at = heading(text, "next-steps-v20").unwrap();
        assert_eq!(&text[at], "Next steps: v2.0!");
        assert_eq!(heading(text, "next-steps"), None, "in code");
    }
}
