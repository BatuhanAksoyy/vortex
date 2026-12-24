//! What the status bar tells of the file shown: where the cursor is and how
//! the file is indented, each to be changed there.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, Context, Entity, SharedString, Subscription, WeakEntity, Window,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::EditorState,
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    },
};
use vortex_project::Indent;

use super::{EditorPane, document::Document};
use crate::{commands::GoToLine, config};

const INDENTS: [Indent; 4] = [
    Indent::Spaces(2),
    Indent::Spaces(4),
    Indent::Spaces(8),
    Indent::Tab,
];

pub struct EditorStatus {
    document: WeakEntity<Document>,
    /// `Ln 17, Col 4`
    place: SharedString,
    _moved: Subscription,
}

impl EditorPane {
    /// What the status bar shows of the file, while its text shows.
    pub fn status(&self, cx: &gpui_kit::App) -> Option<Entity<EditorStatus>> {
        let document = self.active_document()?.read(cx);
        document.shows_text().then(|| document.status.clone())
    }
}

impl EditorStatus {
    pub(super) fn new(
        document: WeakEntity<Document>,
        editor: &Entity<EditorState>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            document,
            place: place(editor.read(cx)),
            _moved: cx.observe(editor, |this, editor, cx| {
                let place = place(editor.read(cx));
                if this.place != place {
                    this.place = place;
                    cx.notify();
                }
            }),
        }
    }

    fn render_indent(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let document = self.document.upgrade()?;
        document.read(cx).text_path()?;
        let own = Indent::Spaces(usize::from(config::settings(cx).editor.tab_size));
        let shown = document.read(cx).indent.unwrap_or(own);
        let button = Button::new("status-indent")
            .ghost()
            .xsmall()
            .label(label(shown))
            .tooltip("How this file is indented");
        Some(
            button.dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
                let items = INDENTS.map(|indent| choice(&document, indent, indent == shown));
                items.into_iter().fold(menu, PopupMenu::item)
            }),
        )
    }
}

/// Indents the file by `indent` once picked.
fn choice(document: &Entity<Document>, indent: Indent, now: bool) -> PopupMenuItem {
    let document = document.clone();
    let item = PopupMenuItem::new(label(indent)).checked(now);
    item.on_click(move |_, window, cx| {
        document.update(cx, |it, cx| it.set_indent(indent, window, cx));
    })
}

fn label(indent: Indent) -> String {
    match indent {
        Indent::Tab => "Tab".to_owned(),
        Indent::Spaces(width) => format!("Spaces: {width}"),
    }
}

fn place(editor: &EditorState) -> SharedString {
    let at = editor.cursor_position();
    let selected = editor.selected_text().chars().count();
    let selected = if selected > 0 {
        format!(" ({selected} selected)")
    } else {
        String::new()
    };
    format!("Ln {}, Col {}{selected}", at.line + 1, at.character + 1).into()
}

impl Render for EditorStatus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .child(
                Button::new("status-place")
                    .ghost()
                    .xsmall()
                    .label(self.place.clone())
                    .tooltip_with_action("Go to line", &GoToLine, None)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(GoToLine), cx)),
            )
            .children(self.render_indent(cx))
    }
}
