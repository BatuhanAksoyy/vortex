//! Opening a file in a tab of its own, or the tab that has it, at a place in
//! it.

use std::{ops::Range, path::PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Window,
    component::{
        WindowExt as _,
        input::{EditorState, Position},
        notification::Notification,
    },
};
use vortex_settings::MarkdownView;

use super::{
    Document, EditorPane, Keyboard,
    document::{Contents, file_title},
    preview::Kind,
    reading::read_opened,
};
use crate::config;

/// More lines than a pane shows, which keeps the cursor in its middle.
const MIDDLE: Option<usize> = Some(1000);

/// A place in a file.
#[derive(Clone, Debug, Default)]
pub struct Spot {
    /// From 0.
    pub line: u32,
    /// What to select in the line, in bytes; empty puts the cursor there.
    pub columns: Range<usize>,
}

impl From<u32> for Spot {
    fn from(line: u32) -> Self {
        Self {
            line,
            columns: 0..0,
        }
    }
}

/// What to open and how.
pub struct Request {
    pub path: PathBuf,
    pub spot: Option<Spot>,
    pub keyboard: Keyboard,
    /// A Markdown file shows as it reads.
    pub preview: bool,
    /// The heading to show of it then, as links name it.
    pub heading: Option<String>,
}

impl Request {
    /// `path` with the cursor in `line`, from 0, ready to be typed in.
    pub fn at(path: PathBuf, line: Option<u32>) -> Self {
        Self {
            path,
            spot: line.map(Spot::from),
            keyboard: Keyboard::Taken,
            preview: false,
            heading: None,
        }
    }
}

impl EditorPane {
    /// Opens `path` with the cursor at `spot`.
    pub fn open_at(
        &mut self,
        path: PathBuf,
        spot: Option<Spot>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let request = Request {
            spot,
            ..Request::at(path, None)
        };
        self.open(request, window, cx);
    }

    pub fn open(&mut self, mut request: Request, window: &mut Window, cx: &mut Context<Self>) {
        // One path for a file, whatever way a link led to it.
        request.path = vortex_sys::tidied(&request.path);
        if self.show_open(&request, window, cx) {
            return;
        }
        let read = cx.background_spawn({
            let path = request.path.clone();
            async move { read_opened(&path) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = read.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(read) => this.add_file(&request, read, window, cx),
                Err(error) => {
                    // Nothing else shows that the file was asked for.
                    let message = format!("Cannot open {}: {error:#}", request.path.display());
                    let failed = Notification::error(message).autohide(false);
                    window.push_notification(failed, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn add_file(
        &mut self,
        request: &Request,
        (kind, text): (Kind, String),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Opened twice in a row, the second read ends after the first.
        if self.show_open(request, window, cx) {
            return;
        }
        let path = &request.path;
        let contents = Contents {
            title: file_title(path),
            language: vortex_project::language_for_path(path).unwrap_or("text"),
            path: Some(path.clone()),
            text,
            kind,
        };
        let read_first = config::settings(cx).editor.markdown == MarkdownView::Preview;
        let document = cx.new(|cx| Document::new(contents, window, cx));
        if read_first && request.spot.is_none() {
            document.update(cx, |document, cx| document.set_preview(true, cx));
        }
        self.push_tab(document, window, cx);
        self.show_open(request, window, cx);
    }

    /// Shows the tab of the file asked for; `false` when it has none.
    pub(super) fn show_open(
        &mut self,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let open = self
            .documents()
            .position(|document| document.read(cx).path() == Some(&request.path));
        let Some(ix) = open else {
            return false;
        };
        let document = self.tabs[ix].document.clone();
        // Moving the editor's cursor focuses the editor.
        let left = window.focused(cx);
        let left = left.filter(|_| request.keyboard == Keyboard::LeftWhereItIs);
        document.update(cx, |document, cx| {
            if request.preview {
                document.preview_at(request.heading.as_deref(), cx);
            } else if let Some(spot) = &request.spot {
                document.go_to(spot, window, cx);
            }
        });
        if let Some(left) = left {
            left.focus(window, cx);
        }
        self.show_tab(ix, request.keyboard, window, cx);
        true
    }

    /// Opens a read-only JSON document that has no file on disk.
    pub fn open_virtual_json(
        &mut self,
        title: &'static str,
        text: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.documents().position(|document| {
            let document = document.read(cx);
            document.path().is_none() && document.title() == title
        });
        if let Some(ix) = open {
            self.activate(ix, window, cx);
            return;
        }
        let contents = Contents {
            title: title.into(),
            path: None,
            text: text.to_owned(),
            kind: Kind::Text,
            language: "json",
        };
        self.add_tab(contents, window, cx);
    }

    pub(super) fn add_tab(
        &mut self,
        contents: Contents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let document = cx.new(|cx| Document::new(contents, window, cx));
        self.adopt(document, window, cx);
    }
}

impl Document {
    /// Where the cursor is.
    pub fn spot(&self, cx: &App) -> Spot {
        let editor = self.editor.read(cx);
        let before = &editor.value()[..editor.cursor()];
        let column = before.len() - before.rfind('\n').map_or(0, |at| at + 1);
        Spot {
            line: editor.cursor_position().line,
            columns: column..column,
        }
    }

    /// Selects `spot` and shows it with the lines around it.
    pub fn go_to(&mut self, spot: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_preview() {
            self.set_preview(false, cx);
        }
        self.editor.update(cx, |editor, cx| {
            let line = Position::new(spot.line, 0);
            editor.set_cursor_position(line, window, cx);
            let start = editor.cursor();
            editor.set_cursor_surrounding_lines(MIDDLE, window, cx);
            editor.set_selected_range(start + spot.columns.start..start + spot.columns.end, cx);
            // Drawn once in the middle, it is let go of: the cursor may
            // move about the pane again.
            cx.on_next_frame(window, |_, window, cx| cx.on_next_frame(window, let_go));
        });
    }
}

fn let_go(editor: &mut EditorState, window: &mut Window, cx: &mut Context<EditorState>) {
    editor.set_cursor_surrounding_lines(None, window, cx);
}
