//! What outlives a conversation's session: that its turn had not ended, so
//! the user can have it go on, and the message being written.

use std::time::{Duration, SystemTime};

use gpui_kit::{App, Context, Subscription, Task, Window};

use super::{ChatEvent, ChatView};
use crate::{
    attachment::Attachment,
    clock,
    drafts::{Draft, Drafts},
    kept_notes::Stopped,
    transcript::{Status, Tone},
};

/// How long the box stays as it is before it is written down.
const SETTLED: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Drafting {
    /// What the draft is kept under while there is no conversation yet.
    blank_key: Option<String>,
    settling: Option<Task<()>>,
    /// The files a message is written beside; see `unsaved`.
    pub(super) unsaved: Option<super::unsaved::UnsavedFiles>,
}

impl ChatView {
    /// Follows the chat closing, alone or with Vortex.
    pub(super) fn follow_closing(cx: &mut Context<Self>) -> [Subscription; 2] {
        [
            cx.on_release(Self::note_closed),
            cx.on_app_quit(|this, cx| {
                this.note_closed(cx);
                super::live::LiveSession::end(this.session.take())
            }),
        ]
    }

    /// Writes down now what would be lost with the session.
    pub(super) fn note_closed(&mut self, cx: &mut App) {
        if self.status() == Status::Running {
            self.kept.stop(SystemTime::now());
            if let Some((path, contents)) = self.kept.take_changes() {
                super::session::write_kept(&path, &contents);
            }
        }
        // What still waits to be sent would go with the session.
        let mut draft = Draft::default();
        for message in self.waiting() {
            let mut waiting = Draft::new(message.text.clone());
            waiting.files.clone_from(&message.files);
            waiting.others = message.pictures.iter().map(pasted_picture).collect();
            draft.append(waiting);
        }
        draft.append(self.draft(cx));
        self.keep(draft, cx);
    }

    /// Tells of the turn the conversation was closed in, which the row
    /// offers to go on with.
    pub(super) fn tell_unfinished(&mut self) {
        let Some(Stopped { at }) = self.kept.unfinished() else {
            return;
        };
        self.transcript.close_unfinished();
        let text = at.map_or_else(
            || "Stopped before it was done, as Vortex closed".to_owned(),
            |at| {
                let at = clock::sent_label(at, SystemTime::now());
                format!("Stopped at {at}, as the session was closed")
            },
        );
        let _ = self.transcript.notice(text, Tone::Stopped);
    }

    /// Whether the box holds something written for no conversation yet, and
    /// what that is kept under.
    #[must_use]
    pub fn blank_draft(&self) -> Option<&str> {
        self.drafting.blank_key.as_deref()
    }

    pub(super) fn keep_draft_soon(&mut self, cx: &mut Context<Self>) {
        self.drafting.settling = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLED).await;
            let _ = this.update(cx, Self::keep_settled_draft);
        }));
    }

    fn keep_settled_draft(&mut self, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        if self.keep(draft, cx) {
            cx.emit(ChatEvent::DraftKept);
        }
    }

    /// Whether what a blank chat is kept with changed.
    fn keep(&mut self, draft: Draft, cx: &mut App) -> bool {
        self.drafting.settling = None;
        let conversation = self.session_id().filter(|_| !self.is_blank());
        if let Some(id) = conversation.map(str::to_owned) {
            Drafts::keep(&id, draft, cx);
            let blank = self.drafting.blank_key.take();
            return blank.is_some_and(|key| Drafts::keep(&key, Draft::default(), cx));
        }
        if draft.is_empty() {
            let blank = self.drafting.blank_key.take();
            return blank.is_some_and(|key| Drafts::keep(&key, draft, cx));
        }
        let new = self.drafting.blank_key.is_none();
        let key = self.drafting.blank_key.get_or_insert_with(blank_key);
        Drafts::keep(key, draft, cx);
        new
    }

    fn draft(&self, cx: &App) -> Draft {
        let mut draft = Draft::new(self.composer.read(cx).value().to_string());
        for attachment in &self.attachments {
            match attachment {
                Attachment::Pasted(text) => draft.pasted.push(text.clone()),
                Attachment::File(path) => draft.files.push(path.clone()),
                Attachment::Picture { .. } | Attachment::Note { .. } | Attachment::Lines { .. } => {
                    draft.others.push(attachment.clone());
                }
            }
        }
        draft
    }

    /// Forgets what is written, as it goes on in another conversation.
    pub(super) fn take_draft_along(&mut self, cx: &mut App) {
        if let Some(id) = self.session_id().map(str::to_owned) {
            Drafts::keep(&id, Draft::default(), cx);
        }
    }

    /// Shows what was being written for conversation `key`, or in a blank
    /// chat kept under it, in place of what the box holds. What was written
    /// before there was a conversation comes along after it.
    pub fn restore_draft(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut draft = Drafts::of(key, cx).unwrap_or_default();
        if self.is_blank() {
            self.drafting.blank_key = Some(key.to_owned());
        } else if let Some(blank) = self.drafting.blank_key.take() {
            let written = Drafts::of(&blank, cx).unwrap_or_default();
            Drafts::keep(&blank, Draft::default(), cx);
            draft.append(written);
        }
        self.show_in_composer(&draft.text, window, cx);
        let pasted = draft.pasted.into_iter().map(Attachment::Pasted);
        let files = draft.files.into_iter().map(Attachment::File);
        self.attachments = pasted.chain(files).chain(draft.others).collect();
        cx.notify();
    }
}

fn pasted_picture(picture: &vortex_agent::Picture) -> Attachment {
    Attachment::Picture {
        name: "Pasted image".into(),
        picture: picture.clone(),
    }
}

/// Unlike any other chat's, also one of another run of Vortex.
fn blank_key() -> String {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    format!("blank-{}", now.map_or(0, |since| since.as_nanos()))
}
