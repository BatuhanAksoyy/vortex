//! Closing tabs without losing what was typed.

use std::path::PathBuf;

use gpui_kit::{AsyncWindowContext, Context, Entity, Task, WeakEntity, Window};
use vortex_chat::alert::{self, Choice};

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
            self.ask_to_save(documents, window, cx);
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
}

impl EditorPane {
    fn ask_to_save(
        &self,
        documents: Vec<Entity<Document>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut unsaved = documents
            .iter()
            .filter(|document| document.read(cx).is_dirty());
        let title = match (unsaved.next(), unsaved.count()) {
            (Some(document), 0) => self.name_of(document, cx),
            (_, more) => format!("{} files", more + 1),
        };
        let pane = cx.entity().downgrade();
        let (saved, discarded) = ((pane.clone(), documents.clone()), (pane, documents));
        let discard = Choice::new("discard-changes", "Don't Save", move |window, cx| {
            let (pane, documents) = &discarded;
            let _ = pane.update(cx, |pane, cx| pane.remove_these(documents, window, cx));
        });
        let save = Choice::new("save-changes", "Save", move |window, cx| {
            let (pane, documents) = &saved;
            let _ = pane.update(cx, |_, cx| {
                save_these(documents.clone(), window, cx);
            });
        });
        alert::ask(
            format!("Save the changes to {title}?"),
            "They will be lost if you don't save them.",
            vec![discard, Choice::cancel("cancel-close"), save.main()],
            window,
            cx,
        );
    }
}

/// Saves `documents` and closes them, one after another as each may ask
/// something.
fn save_these(documents: Vec<Entity<Document>>, window: &mut Window, cx: &mut Context<EditorPane>) {
    cx.spawn_in(window, async move |pane, cx| {
        for document in &documents {
            save_and_close(&pane, document, cx).await;
        }
    })
    .detach();
}

/// Left open when it was not saved.
async fn save_and_close(
    pane: &WeakEntity<EditorPane>,
    document: &Entity<Document>,
    cx: &mut AsyncWindowContext,
) {
    let save = document.update_in(cx, |document, window, cx| {
        if document.is_dirty() {
            document.save(window, cx)
        } else {
            Task::ready(true)
        }
    });
    let Ok(save) = save else {
        return;
    };
    if save.await {
        let _ = pane.update_in(cx, |pane, window, cx| pane.remove(document, window, cx));
    }
}
