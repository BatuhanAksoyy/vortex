//! Files shown as what they are rather than as text: pictures, and Markdown
//! rendered beside its source.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, Image, ImageFormat, ImageSource, ScrollHandle, SharedString, SharedUri,
    Subscription, TestSupportExt, Window,
    component::{
        ActiveTheme as _,
        diff::DiffState,
        text::{FrontmatterPlugin, MarkdownExtensions, TextView, TextViewState},
    },
    div, retain_all,
};
use vortex_chat::{LinkTarget, decoded, link_target};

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

    /// Shows a Markdown file as it reads, at `heading` if one is named.
    pub(super) fn preview_at(&mut self, heading: Option<&str>, cx: &mut Context<Self>) {
        self.set_preview(true, cx);
        if let Some(heading) = heading {
            self.go_to_heading(heading, cx);
        }
    }

    /// Scrolls to the heading a link such as `#next-steps` names.
    pub(super) fn go_to_heading(&mut self, anchor: &str, cx: &mut Context<Self>) {
        self.rendered.sought = None;
        let text = self.text(cx).to_string();
        let Some(heading) = heading(&text, anchor) else {
            return;
        };
        let read = self.rendered.state.update(cx, |rendered, cx| {
            let shown = rendered.rendered_text().range_for_source(heading)?;
            if let Err(error) = rendered.reveal_range(shown, cx) {
                log::warn!("cannot go to a heading: {error}");
            }
            Some(())
        });
        if read.is_none() {
            // A long text is still being read when it is first shown.
            let anchor = anchor.to_owned();
            let again = cx.observe(&self.rendered.state, move |this, _, cx| {
                this.go_to_heading(&anchor, cx);
            });
            self.rendered.sought = Some(again);
        }
    }

    fn follow_link(&mut self, target: &str, cx: &mut Context<Self>) {
        if let Some(anchor) = target.strip_prefix('#') {
            self.go_to_heading(&decoded(anchor), cx);
            return;
        }
        match link_target(target) {
            LinkTarget::File(file) => {
                let folder = self.path().and_then(Path::parent);
                let (path, line) = file.under(folder.unwrap_or(Path::new("")));
                let path = from_repository(&path, folder).unwrap_or(path);
                let heading = file.heading().map(str::to_owned);
                cx.emit(OpenLink {
                    path,
                    line,
                    heading,
                });
            }
            LinkTarget::Web => cx.open_url(target),
            LinkTarget::Nothing => {}
        }
    }
}

/// Where the words of the heading `anchor` names are in `text`.
fn heading(text: &str, anchor: &str) -> Option<std::ops::Range<usize>> {
    let anchor = anchor.to_lowercase();
    let mut at = 0;
    let mut fenced = false;
    let mut names: HashMap<String, usize> = HashMap::new();
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let trimmed = line.trim();
        fenced ^= trimmed.starts_with("```") || trimmed.starts_with("~~~");
        let words = trimmed.trim_start_matches('#').trim();
        if fenced || !trimmed.starts_with('#') {
            continue;
        }
        let slug = slug(words);
        let earlier = names.entry(slug.clone()).or_default();
        // The second of one name is `name-1`.
        let name = match *earlier {
            0 => slug,
            earlier => format!("{slug}-{earlier}"),
        };
        *earlier += 1;
        if name == anchor {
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
    /// Goes to a heading once the text is read.
    sought: Option<Subscription>,
    scroll: ScrollHandle,
}

impl Rendered {
    pub fn new(cx: &mut App) -> Self {
        Self {
            state: cx.new(|cx| TextViewState::markdown("", cx)),
            sought: None,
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
    let local = match link_target(&text) {
        LinkTarget::File(file) => file,
        LinkTarget::Web | LinkTarget::Nothing => return ImageSource::from(uri.clone()),
    };
    let (path, _) = local.under(folder.unwrap_or(Path::new("")));
    if let Some(found) = picture(&path, folder) {
        return ImageSource::from(found);
    }
    missing(&text)
}

/// The picture `path` leads to: with what GitHub's own addresses have after
/// the name, such as `?raw=true`, left out.
fn picture(path: &Path, folder: Option<&Path>) -> Option<PathBuf> {
    let bare = path.to_str().and_then(|path| path.split_once('?'));
    let bare = bare.map(|(path, _)| PathBuf::from(path));
    let mut paths = std::iter::once(path.to_owned()).chain(bare);
    paths.find_map(|path| {
        let there = path.is_file().then(|| path.clone());
        there.or_else(|| from_repository(&path, folder))
    })
}

/// `path` as one from the top of the repository `folder` is in, which is
/// where a `/` before it begins in Markdown, when something is there.
fn from_repository(path: &Path, folder: Option<&Path>) -> Option<PathBuf> {
    let inside = path.strip_prefix("/").ok().filter(|_| !path.exists())?;
    let mut above = folder?.ancestors();
    let top = above.find(|folder| folder.join(".git").exists())?;
    let path = top.join(inside);
    path.exists().then_some(path)
}

/// Says that a picture is not there, which would leave nothing otherwise.
fn missing(name: &str) -> ImageSource {
    let said = format!("Picture not found: {name}");
    let width = said.chars().count() * 8 + 16;
    let said = said
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    // A gray that is read on a light and on a dark background.
    let drawn = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='24'>\
         <text x='2' y='16' font-size='13' font-family='sans-serif' fill='#808080'>{said}</text></svg>"
    );
    let image = Image::from_bytes(ImageFormat::Svg, drawn.into_bytes());
    ImageSource::from(Arc::new(image))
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

    #[test]
    fn headings_of_one_name_are_told_apart_by_number() {
        let text = "## Kullanım\n## Riskler\n## Kullanım\n";
        assert_eq!(heading(text, "kullanım").unwrap().start, 3);
        let second = heading(text, "kullanım-1").unwrap();
        assert_eq!(second.start, text.rfind("Kullanım").unwrap());
        assert_eq!(heading(text, "kullanım-2"), None);
    }

    #[test]
    fn pictures_are_found_as_github_finds_them() {
        let dir = tempfile::tempdir().unwrap();
        let docs = dir.path().join("docs");
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::create_dir_all(&docs).unwrap();
        let file = docs.join("a b.png");
        std::fs::write(&file, "").unwrap();
        let found = |uri: &str| match link_target(uri) {
            LinkTarget::File(link) => picture(&link.under(&docs).0, Some(&docs)),
            _ => None,
        };
        for uri in ["a%20b.png", "a b.png?raw=true", "/docs/a%20b.png"] {
            assert_eq!(found(uri).as_ref(), Some(&file), "{uri}");
        }
        assert_eq!(found("/a%20b.png"), None);
    }
}
