//! The text in the message box: one for each repository, as it is written
//! for the changes of the one shown.

use std::{collections::HashMap, path::PathBuf};

use gpui_kit::{Context, SharedString, Window};

use super::GitPage;

#[derive(Default)]
pub(super) struct Drafts {
    /// The repository the text in the box is for.
    of: Option<PathBuf>,
    /// Those of the others.
    others: HashMap<PathBuf, SharedString>,
    /// What git prepared, which Vortex put in the box, and the repository it
    /// did for.
    offered: Option<(PathBuf, SharedString)>,
}

impl GitPage {
    /// Shows the text written for the repository shown now.
    pub(super) fn follow_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.repo.read(cx).status().map(|it| it.root.clone());
        let Some(root) = root.filter(|root| self.drafts.of.as_ref() != Some(root)) else {
            return;
        };
        let next = self.drafts.others.remove(&root);
        let Some(before) = self.drafts.of.replace(root) else {
            return;
        };
        let text = self.message.read(cx).value();
        self.drafts.others.insert(before, text);
        self.set_message(next.unwrap_or_default(), window, cx);
    }

    /// Puts what git `prepared` for the commit that ends a merge in the box,
    /// unless something is written there; `None` once no such commit waits,
    /// which takes it out again.
    pub(super) fn offer(
        &mut self,
        prepared: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.drafts.of.clone() else {
            return;
        };
        let Some(prepared) = prepared else {
            let ended = self.drafts.offered.take_if(|(of, _)| *of == root);
            if let Some((_, offered)) = ended {
                self.take_out(&offered, window, cx);
            }
            return;
        };
        if self.message.read(cx).value().trim().is_empty() {
            let prepared = SharedString::from(prepared);
            self.drafts.offered = Some((root, prepared.clone()));
            self.set_message(prepared, window, cx);
        }
    }

    /// Empties the box if it still holds `text`.
    pub(super) fn take_out(
        &mut self,
        text: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.message.read(cx).value() == *text {
            self.set_message(SharedString::default(), window, cx);
        }
    }

    fn set_message(&self, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.message
            .update(cx, |message, cx| message.set_value(text, window, cx));
    }
}
