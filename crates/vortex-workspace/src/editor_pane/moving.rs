//! Moving an open file from one editor pane to another, unsaved changes
//! and all, so a file is never open twice with two texts.

use std::path::Path;

use gpui_kit::{Context, Entity, Window};

use super::{AskClose, EditorPane, EditorTab, OpenLink, Request, Saved, document::Document};

impl EditorPane {
    /// Whether the pane has `path` open.
    pub fn shows(&self, path: &Path, cx: &gpui_kit::App) -> bool {
        self.documents()
            .any(|document| document.read(cx).path() == Some(path))
    }

    /// Takes the shown file out of the pane, to move it to another.
    pub fn take_active(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Document>> {
        let document = self.active_document()?.clone();
        self.remove(&document, window, cx);
        Some(document)
    }

    /// Shows `document`, new or taken out of another pane.
    pub fn adopt(
        &mut self,
        document: Entity<Document>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.push_tab(document, window, cx);
        self.activate(self.tabs.len() - 1, window, cx);
    }

    pub(super) fn push_tab(
        &mut self,
        document: Entity<Document>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscriptions = [
            cx.observe(&document, |_, _, cx| cx.notify()),
            cx.subscribe(&document, |_, _, saved: &Saved, cx| cx.emit(saved.clone())),
            cx.subscribe_in(&document, window, |this, _, link: &OpenLink, window, cx| {
                // As it was linked to: from what is read to what is read.
                let request = Request {
                    preview: link.line.is_none(),
                    heading: link.heading.clone(),
                    ..Request::at(link.path.clone(), link.line)
                };
                this.open(request, window, cx);
            }),
            cx.subscribe_in(
                &document,
                window,
                |this, document, _: &AskClose, window, cx| {
                    this.remove(document, window, cx);
                },
            ),
        ];
        self.tabs.push(EditorTab {
            id: self.next_id,
            document,
            _subscriptions: subscriptions,
        });
        self.next_id += 1;
    }
}
