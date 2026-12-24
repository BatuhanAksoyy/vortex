//! Closing tabs without losing what was typed.

use std::path::PathBuf;

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
    },
};

use super::{EditorPane, document::Document};

/// Files closed before the last this many are not kept to reopen.
const MAX_CLOSED: usize = 20;

impl EditorPane {
    /// Closes the active tab, asking first when it has unsaved changes.
    pub fn close_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.active_document().cloned() else {
            return;
        };
        self.close_these(vec![document], window, cx);
    }

    pub(super) fn close(
        &mut self,
        document: &Entity<Document>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Shown first, so it is clear which file the question is about.
        if let Some(ix) = self.tabs.iter().position(|tab| tab.document == *document) {
            self.activate(ix, window, cx);
            self.close_active(window, cx);
        }
    }

    pub(super) fn close_others(
        &mut self,
        keep: &Entity<Document>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let others = self.documents().filter(|document| *document != keep);
        self.close_these(others.cloned().collect(), window, cx);
    }

    pub(super) fn close_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_these(self.documents().cloned().collect(), window, cx);
    }

    /// Closes `documents`, asking once for all of them when any has unsaved
    /// changes.
    fn close_these(
        &mut self,
        documents: Vec<Entity<Document>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if documents
            .iter()
            .any(|document| document.read(cx).is_dirty())
        {
            ask(documents, window, cx);
        } else {
            self.remove_these(&documents, window, cx);
        }
    }

    fn remove_these(
        &mut self,
        documents: &[Entity<Document>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for document in documents {
            self.remove(document, window, cx);
        }
    }

    pub(super) fn remove(
        &mut self,
        document: &Entity<Document>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.tabs.iter().position(|tab| tab.document == *document) else {
            return;
        };
        self.tabs.remove(ix);
        let closed = document.read(cx);
        if let Some(path) = closed.path().map(PathBuf::from) {
            let spot = closed.spot(cx);
            self.closed.push((path, spot));
            if self.closed.len() > MAX_CLOSED {
                self.closed.remove(0);
            }
        }
        if self.tabs.is_empty() {
            self.active = None;
            cx.notify();
        } else {
            self.activate(ix.min(self.tabs.len() - 1), window, cx);
        }
    }

    /// Opens the file closed last again where its cursor was; `false` when
    /// none closed here is still there.
    pub fn reopen_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        while let Some((path, spot)) = self.closed.pop() {
            if path.is_file() && !self.shows(&path, cx) {
                self.open_at(path, Some(spot), window, cx);
                return true;
            }
        }
        false
    }

    fn save_these(
        &mut self,
        documents: &[Entity<Document>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for document in documents {
            self.save_and_close(document, window, cx);
        }
    }

    fn save_and_close(
        &mut self,
        document: &Entity<Document>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !document.read(cx).is_dirty() {
            self.remove(document, window, cx);
            return;
        }
        let save = document.update(cx, |document, cx| document.save(window, cx));
        let document = document.clone();
        cx.spawn_in(window, async move |this, cx| {
            // Left open when it could not be written.
            if save.await {
                let _ = this.update_in(cx, |this, window, cx| this.remove(&document, window, cx));
            }
        })
        .detach();
    }
}

fn ask(documents: Vec<Entity<Document>>, window: &mut Window, cx: &mut Context<EditorPane>) {
    let mut unsaved = documents
        .iter()
        .filter(|document| document.read(cx).is_dirty());
    let title = match (unsaved.next(), unsaved.count()) {
        (Some(document), 0) => document.read(cx).title().to_string(),
        (_, more) => format!("{} files", more + 1),
    };
    let pane = cx.entity().downgrade();
    window.open_alert_dialog(cx, move |alert, _, _| {
        let saved = (pane.clone(), documents.clone());
        let discarded = (pane.clone(), documents.clone());
        let footer = DialogFooter::new()
            .child(Button::new("discard-changes").label("Don't Save").on_click(
                move |_, window, cx| {
                    window.close_dialog(cx);
                    let (pane, documents) = &discarded;
                    let _ = pane.update(cx, |pane, cx| pane.remove_these(documents, window, cx));
                },
            ))
            .child(
                Button::new("cancel-close")
                    .label("Cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                Button::new("save-changes")
                    .primary()
                    .label("Save")
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        let (pane, documents) = &saved;
                        let _ = pane.update(cx, |pane, cx| pane.save_these(documents, window, cx));
                    }),
            );
        alert
            .title(format!("Save the changes to {title}?"))
            .description("They will be lost if you don't save them.")
            .footer(footer)
    });
}
