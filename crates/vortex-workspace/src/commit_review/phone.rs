//! The commit an agent asked for, as a paired phone is asked about it.

use std::fmt::Write as _;

use gpui_kit::{App, Context, Window};
use vortex_chat::Ask;

use super::CommitReview;

/// Starts the request id of a commit, which the chat's agent did not ask
/// for as a permission.
pub(crate) const COMMIT_REQUEST: &str = "commit:";

impl CommitReview {
    /// The card in a phone's words. Its request is another one once a commit
    /// failed, for the phone to ask again and say why.
    pub(crate) fn phone_ask(&self, id: gpui_kit::EntityId, cx: &App) -> Ask {
        let mut detail = String::new();
        if let Some(error) = &self.error {
            let _ = write!(detail, "{error}\n\n");
        }
        detail.push_str(self.message.read(cx).value().trim());
        detail.push('\n');
        for file in self.files.iter().filter(|file| file.taken) {
            let (letter, path) = (file.letter, &file.path);
            let _ = write!(
                detail,
                "\n{letter} {path}  +{} −{}",
                file.added, file.removed
            );
        }
        if let Some(stays) = self.stays() {
            let _ = write!(detail, "\n\n{stays}");
        }
        Ask {
            request: format!("{COMMIT_REQUEST}{}:{}", id.as_u64(), self.tries),
            title: self.title(),
            detail,
            note: true,
            ..Ask::default()
        }
    }

    /// What the phone's two buttons say, as the card's do.
    pub(crate) fn phone_words(&self) -> (&'static str, &'static str) {
        (self.commit_word(), "Reject")
    }

    /// The phone's answer: commits, or rejects it with `note` for the agent.
    pub(crate) fn answer_from_phone(
        &mut self,
        commits: bool,
        note: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if commits {
            self.commit(window, cx);
            return;
        }
        if !note.trim().is_empty() {
            let field = self.note.clone();
            field.update(cx, |field, cx| field.set_value(note, window, cx));
        }
        self.reject(cx);
    }
}
