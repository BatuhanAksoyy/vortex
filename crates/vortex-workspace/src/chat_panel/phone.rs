//! What a paired phone is asked of a session and answers: the agent's own
//! requests, a site its browser waits on, and a commit under review.

use gpui_kit::{App, Context, Entity, Window};
use vortex_chat::{Ask, RemoteAnswer};
use vortex_remote::Answers;

use super::{ChatPanel, ChatPanelEvent};
use crate::{commit_review::COMMIT_REQUEST, terminal::TerminalTabs};

impl ChatPanel {
    /// What waits for the user, and the words of the answers to it.
    pub fn phone_ask(&self, cx: &App) -> Option<(Ask, Answers)> {
        if let Some(ask) = self.chat.read(cx).remote_ask() {
            let (lasting, allows) = ask.lasting.clone().unwrap_or_default();
            let answers = Answers {
                lasting,
                allows,
                note: ask.note,
                ..Answers::default()
            };
            return Some((ask, answers));
        }
        let (review, _) = self.review.as_ref()?;
        let ask = review.read(cx).phone_ask(review.entity_id(), cx);
        let (yes, no) = review.read(cx).phone_words();
        let answers = Answers {
            yes: yes.to_owned(),
            no: no.to_owned(),
            note: true,
            ..Answers::default()
        };
        Some((ask, answers))
    }

    /// Answers `request` for the phone, if it is what is still asked.
    pub fn answer_phone(
        &mut self,
        request: &str,
        answer: RemoteAnswer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = self.phone_ask(cx);
        if asked.is_none_or(|(asked, _)| asked.request != request) {
            return;
        }
        let allows = !matches!(answer, RemoteAnswer::No(_));
        // The browser asks about a site, not the agent: its panel answers.
        if self.chat.read(cx).remote_asks_site(request) {
            cx.emit(ChatPanelEvent::SiteAnswer(allows));
        } else if request.starts_with(COMMIT_REQUEST) {
            let review = self.review.as_ref().map(|(review, _)| review.clone());
            let note = match answer {
                RemoteAnswer::No(note) => note.unwrap_or_default(),
                _ => String::new(),
            };
            let Some(review) = review else {
                return;
            };
            review.update(cx, |review, cx| {
                review.answer_from_phone(allows, note, window, cx);
            });
        } else {
            self.chat.update(cx, |chat, cx| {
                chat.remote_answer(request, answer, window, cx);
            });
        }
    }

    /// The session's terminals, once it had any.
    pub fn terminals(&self) -> Option<&Entity<TerminalTabs>> {
        self.terminals.as_ref().map(|(tabs, _)| tabs)
    }
}
