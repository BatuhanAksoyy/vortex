//! Files edited and not saved while a message is written: the agent reads
//! what is on disk, so what the user talks about may not be there yet.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, SharedString,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
};

use super::{ChatEvent, ChatView, limit_notice::notice};
use crate::backends::title;

/// The names of the files in the chat's folder with changes not saved.
pub type UnsavedFiles = Rc<dyn Fn(&App) -> Vec<SharedString>>;

impl ChatView {
    /// Has the chat say, as a message is written, which of these files the
    /// agent does not see as they are.
    pub fn watch_unsaved(&mut self, files: UnsavedFiles) {
        self.drafting.unsaved = Some(files);
    }

    pub(super) fn render_unsaved_notice(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.composer.read(cx).value().trim().is_empty() {
            return None;
        }
        let files = self.drafting.unsaved.as_ref()?(cx);
        let agent = title(self.backend.name());
        let text = match files.as_slice() {
            [] => return None,
            [file] => format!("{file} is not saved, so {agent} won't see your changes."),
            files => format!(
                "{} files are not saved, so {agent} won't see your changes.",
                files.len()
            ),
        };
        let button = Button::new("chat-save-files")
            .ghost()
            .small()
            .label("Save")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::SaveFiles)));
        Some(notice("chat-unsaved", text, cx).child(button))
    }
}
