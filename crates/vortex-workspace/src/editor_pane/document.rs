//! One open file: its text, whether it has unsaved changes, and what of it
//! the tab shows.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable as _, Pixels, SharedString, Size,
    Subscription, Task, TestSupportExt, Window,
    component::{
        ActiveTheme as _,
        diff::{Diff, DiffState},
        h_flex,
        input::{Editor, EditorState, InputEvent, Rope, Search},
        v_flex,
    },
    div, px,
};
use vortex_project::Indent;

use super::{
    AskClose, OpenLink, Saved,
    changes::Marks,
    disk::Disk,
    line_keys::Cursors,
    minimap::{self, Minimap},
    options,
    picture::PictureView,
    preview::{self, Kind, Rendered},
    room::{measured, readable_width},
    status::EditorStatus,
    text_menu, unshown,
};
use crate::config;

/// What to open a document with.
pub struct Contents {
    pub title: SharedString,
    /// `None` for read-only virtual documents such as the default settings.
    pub path: Option<PathBuf>,
    pub text: String,
    pub language: &'static str,
    pub kind: Kind,
}

/// What of a document is shown.
pub(super) enum View {
    Text,
    /// A Markdown file or an SVG as it reads or looks.
    Rendered,
    /// The changes since the last commit.
    Changes(Entity<DiffState>),
    /// How the text differs from the file, which was changed meanwhile.
    Clash(Entity<DiffState>),
}

pub struct Document {
    title: SharedString,
    path: Option<PathBuf>,
    pub(super) kind: Kind,
    pub(super) view: View,
    language: &'static str,
    pub(super) editor: Entity<EditorState>,
    pub(super) cursors: Cursors,
    pub(super) status: Entity<EditorStatus>,
    /// Has the keyboard while something other than the text shows.
    page: FocusHandle,
    /// The text on disk, which undoing back to makes it unchanged again.
    saved: Rope,
    dirty: bool,
    /// What became of the file while it was open.
    pub(super) disk: Disk,
    /// How the file itself is indented, if anything says.
    pub(super) indent: Option<Indent>,
    /// The text in the last commit; `None` when the file is not in it.
    pub(super) base: Option<SharedString>,
    pub(super) marks: Marks,
    pub(super) minimap: Entity<Minimap>,
    room: Size<Pixels>,
    pub(super) changed: bool,
    pub(super) picture: Option<Entity<PictureView>>,
    /// A Markdown file as it reads.
    pub(super) rendered: Rendered,
    pub(super) base_load: Option<Task<()>>,
    pub(super) comparing: Option<Task<()>>,
    pub(super) reload: Option<Task<()>>,
    pub(super) auto_save: Option<Task<()>>,
    _edited: Subscription,
}

impl EventEmitter<Saved> for Document {}
impl EventEmitter<OpenLink> for Document {}
impl EventEmitter<AskClose> for Document {}

impl Document {
    pub fn new(contents: Contents, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = config::settings(cx).editor.clone();
        let path = contents.path;
        let indent = path
            .as_deref()
            .and_then(|path| vortex_project::indent_for(path, &contents.text));
        let editor = cx.new(|cx| {
            let editor = EditorState::new(window, cx).language(contents.language);
            options::built(editor, &settings, indent).default_value(contents.text)
        });
        let edited = cx.subscribe_in(&editor, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                this.text_changed(window, cx);
            }
        });
        let document = cx.weak_entity();
        let picture = path.clone().filter(|_| contents.kind.is_picture());
        let mut this = Self {
            title: contents.title,
            view: contents.kind.first_view(),
            kind: contents.kind,
            path,
            language: contents.language,
            saved: editor.read(cx).text().clone(),
            dirty: false,
            disk: Disk::default(),
            indent,
            base: None,
            marks: Marks::new(&editor, cx),
            minimap: cx.new(|cx| Minimap::new(editor.clone(), contents.language, cx)),
            room: Size::default(),
            changed: false,
            cursors: Cursors::default(),
            status: cx.new(|cx| EditorStatus::new(document, &editor, cx)),
            page: cx.focus_handle(),
            picture: picture.map(|path| cx.new(|cx| PictureView::new(path, cx))),
            rendered: Rendered::new(cx),
            editor,
            base_load: None,
            comparing: None,
            reload: None,
            auto_save: None,
            _edited: edited,
        };
        this.load_base(cx);
        this
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn language(&self) -> &'static str {
        self.language
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Whether it differs from the last commit.
    pub fn is_changed(&self) -> bool {
        self.changed
    }

    pub fn shows_changes(&self) -> bool {
        matches!(self.view, View::Changes(_))
    }

    /// Whether it can be shown both as text and as it reads or looks.
    pub fn is_rendered(&self) -> bool {
        matches!(self.kind, Kind::Markdown | Kind::Svg)
    }

    pub fn shows_preview(&self) -> bool {
        matches!(self.view, View::Rendered)
    }

    /// Switches a Markdown file or an SVG between its source and how it
    /// reads or looks.
    pub fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        let shown = self.shows_preview();
        self.set_preview(!shown, cx);
    }

    pub fn set_preview(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.view = if shown && self.is_rendered() {
            View::Rendered
        } else {
            View::Text
        };
        self.show_rendered(cx);
        cx.notify();
    }

    /// The file, unless it is one never read again or written as text.
    pub(super) fn text_path(&self) -> Option<PathBuf> {
        self.path.clone().filter(|_| self.kind.is_text())
    }

    /// Whether it shows its text rather than something made of it.
    pub(super) fn shows_text(&self) -> bool {
        matches!(self.view, View::Text)
            && (self.kind.is_text() || matches!(self.kind, Kind::NotUtf8))
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_text() {
            self.editor
                .update(cx, |editor, cx| editor.focus(window, cx));
        } else {
            self.page.focus(window, cx);
        }
    }

    /// Whether its text has the keyboard.
    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.editor.focus_handle(cx).is_focused(window)
    }

    /// Searches the text of what is shown as something else.
    fn find_in_source(&mut self, _: &Search, window: &mut Window, cx: &mut Context<Self>) {
        if !self.kind.is_text() {
            return;
        }
        self.view = View::Text;
        self.focus(window, cx);
        cx.notify();
        // Once the text is drawn, which is there to search then.
        cx.on_next_frame(window, |_, window, cx| {
            window.dispatch_action(Box::new(Search), cx);
        });
    }

    /// Follows the file to the path it was renamed to.
    pub fn moved_to(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.title = file_title(&path);
        if self.kind.is_text() {
            self.kind = Kind::of(Some(&path));
        }
        if !self.is_rendered() && self.shows_preview() {
            self.view = View::Text;
        }
        if let Some(picture) = &self.picture {
            picture.update(cx, |picture, cx| picture.moved_to(path.clone(), cx));
        }
        self.path = Some(path);
        self.disk = Disk::default();
        self.load_base(cx);
        cx.notify();
    }

    pub fn apply_settings(&self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = config::settings(cx).editor.clone();
        let indent = self.indent;
        self.editor.update(cx, |editor, cx| {
            options::apply(editor, &settings, indent, window, cx);
        });
        // The minimap is shown by the settings it reads when drawn.
        cx.notify();
    }

    pub(super) fn set_indent(
        &mut self,
        indent: Indent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.indent = Some(indent);
        self.apply_settings(window, cx);
    }

    /// The text as it was last read from the file or written to it.
    pub(super) fn known(&self) -> &Rope {
        &self.saved
    }

    pub(super) fn text_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.check_dirty(cx);
        self.save_after_typing(window, cx);
        self.minimap.update(cx, Minimap::text_changed);
        self.compare(cx);
        self.show_rendered(cx);
    }

    pub(super) fn text(&self, cx: &App) -> Rope {
        self.editor.read(cx).text().clone()
    }

    /// `text` is on disk now.
    pub(super) fn saved_as(&mut self, text: Rope, cx: &mut Context<Self>) {
        self.saved = text;
        self.set_disk(Disk::AsKnown, cx);
        self.check_dirty(cx);
    }

    fn check_dirty(&mut self, cx: &mut Context<Self>) {
        let dirty = !same(self.editor.read(cx).text(), &self.saved);
        if self.dirty != dirty {
            self.dirty = dirty;
            cx.notify();
        }
    }

    fn render_text(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (state, edited) = (self.editor.clone(), self.text_path().is_some());
        let editor = Editor::new(&self.editor)
            .readonly(!edited)
            .context_menu(move |menu, _, cx| text_menu::items(menu, &state, edited, cx))
            .bordered(false)
            .size_full()
            .aria_label(format!("Editor {}", self.title))
            .font_family(theme.mono_font_family.clone())
            .text_size(theme.mono_font_size);
        // Only what is left over once the code itself reads well.
        let spare = self.room.width - readable_width(cx);
        let minimap = config::settings(cx).editor.minimap.enabled && spare > px(minimap::WIDTH);
        h_flex()
            .relative()
            .size_full()
            .child(measured(self.room, |this, room| this.room = room, cx))
            .child(
                Self::with_line_keys(cx)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(editor),
            )
            .when(minimap, |this| this.child(self.minimap.clone()))
    }
}

impl Render for Document {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match (&self.kind, &self.view) {
            (Kind::Unshown(why), _) => {
                unshown::page(self.path.as_deref(), why, cx).into_any_element()
            }
            (Kind::Compared(diff), _) | (_, View::Changes(diff) | View::Clash(diff)) => {
                changes(diff).into_any_element()
            }
            (Kind::Markdown, View::Rendered) => {
                preview::markdown(&self.rendered, self.path.as_deref(), cx).into_any_element()
            }
            _ => match self.picture.as_ref().filter(|_| self.shows_picture()) {
                Some(picture) => picture.clone().into_any_element(),
                None => self.render_text(cx).into_any_element(),
            },
        };
        v_flex()
            .size_full()
            .when(matches!(self.kind, Kind::NotUtf8), |this| {
                this.child(preview::not_utf8(cx))
            })
            .children(self.render_disk(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .when(!self.shows_text(), |this| {
                        // As the text box, whose key for Find counts here.
                        this.key_context("Input")
                            .track_focus(&self.page)
                            .on_action(cx.listener(Self::find_in_source))
                    })
                    .child(body),
            )
    }
}

fn changes(diff: &Entity<DiffState>) -> impl IntoElement + use<> {
    div()
        .id("editor-changes")
        .test_support()
        .size_full()
        .child(Diff::new(diff).header_visible(false).size_full())
}

pub(super) fn same(one: &Rope, other: &Rope) -> bool {
    one.len() == other.len() && one == other
}

pub fn file_title(path: &Path) -> SharedString {
    path.file_name()
        .map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
        .into()
}
