//! Reopening a stored conversation: its messages come back into the
//! transcript and the next process resumes it.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{AppContext as _, Context, EventEmitter, Focusable as _, Window};

use vortex_agent::{AgentEvent, PastMessage};

use super::{ChatView, accounts_state::SignIn};
use crate::{
    entry_view::links::Answer,
    kept_notes::KeptNotes,
    transcript::{Entry, EntryId, Status, Transcript},
};

/// A conversation a harness stored, to open in a chat.
pub struct Stored<'a> {
    /// The harness that stored it, by its settings name.
    pub agent: &'a str,
    pub id: &'a str,
    /// Open in another client, so continued as a copy.
    pub open_elsewhere: bool,
}

/// What the window's history list follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatEvent {
    /// Another conversation is shown, or the shown one was saved again.
    SessionChanged,
    /// A message was sent; another conversation cannot be opened until the
    /// turn ends, which `SessionChanged` reports.
    TurnStarted,
    /// The turn ended; `completed` when the agent finished it, not when it
    /// was stopped or failed.
    TurnEnded { completed: bool },
    /// The agent edited this file with a tool made for it.
    FileEdited(PathBuf),
    /// The chat moved to another account.
    AccountChanged,
    /// The permission mode or effort a new process would start with
    /// changed.
    ChoicesChanged,
    /// A file a tool worked on was clicked, to be shown in the editor.
    OpenFile {
        path: PathBuf,
        /// From 0.
        line: Option<u32>,
    },
    /// The terminal of this number, which a tool worked in, was clicked.
    ShowTerminal(u32),
    /// The user wants the files edited and not saved to be saved.
    SaveFiles,
    /// The user asked to install the CLI of harness `agent`, missing here.
    InstallAgent(&'static str),
    /// The user wants to sign an account in at `command`, which needs a
    /// terminal they can answer in.
    RunInTerminal {
        agent: &'static str,
        command: String,
    },
    /// A browser sign-in completed for this harness.
    ProviderSignedIn(&'static str),
    /// The user wants to say where the CLI of harness `agent` is, as it is
    /// not where Vortex looks.
    ChooseAgentPath(&'static str),
    /// What a chat with no conversation yet has written in its box was
    /// kept, or is gone.
    DraftKept,
    /// The user wants a new conversation in a tab of its own.
    NewTab,
    /// Customize mode changed how every chat is laid out.
    LookChanged(crate::look::ChatLook),
}

impl EventEmitter<ChatEvent> for ChatView {}

/// Whether something was said in a conversation. Codex starts one before
/// the first message, and has nothing to resume until then.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Said {
    #[default]
    Nothing,
    /// Since the chat started it.
    Here,
    /// Before: it was opened from the agent's store.
    Before,
}

#[derive(Default)]
pub(super) struct Conversation {
    /// The id the agent stores it under, as it last reported it.
    pub id: String,
    /// It is open in another client: the next process continues a copy,
    /// which then reports an id of its own.
    pub fork: bool,
    /// The name the conversations page lists it under, which the CLI keeps
    /// up to date, so the chat shows the same name.
    pub title: Option<String>,
    pub said: Said,
    /// Its messages could not be read, so what the chat shows is not all of
    /// it; they are read again once the agent's CLI is there.
    pub unread: bool,
}

impl ChatView {
    /// The conversation shown, by the id the agent stores it under; `None`
    /// until the agent reports one.
    #[must_use]
    pub fn session_id(&self) -> Option<&str> {
        self.conversation.as_ref().map(|stored| stored.id.as_str())
    }

    /// The agent works on a message, so it keeps the conversation from here
    /// on, with what it was told as it started.
    pub(super) fn settle(&mut self) {
        if self.status() != Status::Running {
            return;
        }
        if let Some(conversation) = &mut self.conversation {
            if conversation.said == Said::Nothing {
                conversation.said = Said::Here;
            }
            self.handoff = None;
        }
    }

    /// The folder the agent works in.
    #[must_use]
    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    /// Whether nothing was said here yet, so the chat can still move to
    /// another folder or harness.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        let conversation = self.conversation.as_ref();
        let stored = conversation.is_some_and(|it| it.said == Said::Before);
        !stored && self.transcript.len() == 0
    }

    /// Works in `folder` from now on, with a new conversation on `sign_in`;
    /// `None` keeps the one in use.
    pub fn move_to(
        &mut self,
        folder: PathBuf,
        sign_in: Option<&SignIn>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cwd = folder;
        self.session = None;
        if let Some(sign_in) = sign_in {
            self.start_signed_in(sign_in, cx);
        }
        self.new_conversation(window, cx);
    }

    /// The agent's process while it runs, to see what runs under it.
    #[must_use]
    pub fn process_id(&self) -> Option<u32> {
        self.session.as_ref()?.pid
    }

    /// Opens a file from the transcript in the project editor.
    pub fn open_file(&mut self, path: impl AsRef<Path>, cx: &mut Context<Self>) {
        self.open_file_at(path, None, cx);
    }

    /// The same at `line`, from 0.
    pub(crate) fn open_file_at(
        &mut self,
        path: impl AsRef<Path>,
        line: Option<u32>,
        cx: &mut Context<Self>,
    ) {
        let path = self.cwd.join(path);
        cx.emit(ChatEvent::OpenFile { path, line });
    }

    /// What the agent wrote in `entry`, as the chat shows it.
    pub(super) fn written(&self, id: EntryId, entry: &Entry) -> Option<Rc<Answer>> {
        let Entry::Text { text, .. } = entry else {
            return None;
        };
        Some(self.reader.answers.of(id, text, &self.cwd))
    }

    /// The conversation's name: the one it is stored under, or before it
    /// is stored, its first message.
    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.conversation
            .as_ref()
            .and_then(|stored| stored.title.as_deref())
            .or_else(|| self.transcript.title())
    }

    /// Names the conversation shown after the stored conversation list.
    pub fn set_stored_title(&mut self, title: Option<&str>, cx: &mut Context<Self>) {
        let Some(stored) = &mut self.conversation else {
            return;
        };
        if stored.title.as_deref() != title {
            stored.title = title.map(str::to_owned);
            cx.notify();
        }
    }

    /// Names the conversation as the stored list does: a name the user
    /// `given` wins, otherwise the name it was first `listed` under stays,
    /// though the harness's name for it changes as it goes on.
    pub fn name_from_list(
        &mut self,
        given: Option<&str>,
        listed: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let unnamed = self
            .conversation
            .as_ref()
            .is_some_and(|stored| stored.title.is_none());
        if given.is_some() {
            self.set_stored_title(given, cx);
        } else if unnamed {
            self.set_stored_title(listed, cx);
        }
    }

    /// Ends the session and starts over with an empty transcript.
    pub fn new_conversation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_conversation(cx);
        self.take_draft_along(cx);
        self.take_back_waiting(window, cx);
        self.held_warnings.clear();
        self.conversation = None;
        self.history_load = None;
        self.transcript = Transcript::default();
        self.geometry.clear();
        self.toggled.clear();
        self.find = None;
        self.agent.reset_context();
        self.drop_suggestion(window, cx);
        self.recap = super::recap::RecapWatch::default();
        self.scroller
            .update(cx, |scroller, cx| scroller.reset(1, cx));
        self.sync_prompt(window, cx);
        self.sync_spinner(cx);
        self.ensure_session(window, cx);
        let focus = self.composer.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.emit(ChatEvent::SessionChanged);
        cx.notify();
    }

    /// Ends the session and what holds for its conversation alone.
    fn leave_conversation(&mut self, cx: &mut Context<Self>) {
        self.note_closed(cx);
        self.session = None;
        self.handoff = None;
        self.limit.cut = false;
        self.agent.leave_agreed_mode();
    }

    /// Shows the stored conversation and continues it, as a copy when it
    /// is open elsewhere: two writers would interleave one file. Not while
    /// a turn runs, which the restart would cut off.
    pub fn open_session(&mut self, stored: &Stored, window: &mut Window, cx: &mut Context<Self>) {
        let (id, open_elsewhere) = (stored.id, stored.open_elsewhere);
        if self.session_id() == Some(id) || self.status() == Status::Running {
            return;
        }
        if self.switch_backend(stored.agent, window, cx) {
            cx.emit(ChatEvent::AccountChanged);
        }
        self.leave_conversation(cx);
        // They wait with their conversation, in its draft.
        self.forget_waiting();
        self.conversation = Some(Conversation {
            id: id.to_owned(),
            fork: open_elsewhere,
            title: None,
            said: Said::Before,
            unread: false,
        });
        self.transcript = Transcript::default();
        self.geometry.clear();
        self.toggled.clear();
        self.agent.reset_context();
        self.drop_suggestion(window, cx);
        self.recap = super::recap::RecapWatch::default();
        self.scroller
            .update(cx, |scroller, cx| scroller.reset(1, cx));
        self.read_history(id, window, cx);
        self.restore_draft(id, window, cx);
        self.sync_prompt(window, cx);
        self.sync_spinner(cx);
        if !self.cli.unshown {
            self.ensure_session(window, cx);
        }
        cx.emit(ChatEvent::SessionChanged);
        cx.notify();
    }

    fn read_history(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let load = self.backend.past_messages(&self.cwd, id);
        let kept = self.kept_notes(id, cx);
        self.history_load = Some(cx.spawn_in(window, async move |this, cx| {
            let messages = cx.background_spawn(load).await;
            let kept = kept.await;
            let _ = this.update_in(cx, |this, window, cx| match messages {
                Ok(messages) => this.show_history(messages, &kept, window, cx),
                Err(error) => {
                    // What is added to them from now on is written with them.
                    this.kept.restore(&kept.0, &kept.1);
                    this.set_unread(true);
                    let change = this
                        .transcript
                        .push_error(format!("Cannot open the session: {error:#}"));
                    this.apply_change(change, cx);
                }
            });
        }));
    }

    fn set_unread(&mut self, unread: bool) {
        if let Some(conversation) = &mut self.conversation {
            conversation.unread = unread;
        }
    }

    /// Reads the messages again that could not be read before.
    pub(super) fn read_unread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let unread = self.conversation.as_ref().filter(|it| it.unread);
        let Some(id) = unread.map(|conversation| conversation.id.clone()) else {
            return;
        };
        if self.status() != Status::Running {
            self.read_history(&id, window, cx);
        }
    }

    /// Keeps what the chat shows that the agent does not store in `dir`,
    /// one file per conversation, to show it again when reopened.
    pub fn keep_notes_in(&mut self, dir: PathBuf) {
        self.kept.keep_in(dir);
    }

    fn kept_notes(&self, id: &str, cx: &Context<Self>) -> gpui_kit::Task<(String, Vec<u8>)> {
        let (dir, id) = (self.kept.dir().map(Path::to_path_buf), id.to_owned());
        cx.background_spawn(async move {
            let kept = KeptNotes::read(dir.as_deref(), &id);
            (id, kept)
        })
    }

    fn show_history(
        &mut self,
        messages: Vec<PastMessage>,
        (id, kept): &(String, Vec<u8>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kept.restore(id, kept);
        self.set_unread(false);
        let steps = messages.iter().rev().find_map(|message| match message {
            PastMessage::Agent(event @ AgentEvent::Steps(_)) => Some(event.clone()),
            _ => None,
        });
        if let Some(steps) = steps {
            self.agent.apply(&steps);
        }
        self.transcript.restore(self.kept.merge(messages));
        self.tell_unfinished();
        if self.conversation.as_ref().is_some_and(|stored| stored.fork) {
            let _ = self.transcript.push_notice(
                "Open in another program. Messages sent here continue a copy of it.".to_owned(),
            );
        }
        self.tell_removed_account(cx);
        let rows = self.transcript.len() + 1;
        self.scroller
            .update(cx, |scroller, cx| scroller.reset(rows, cx));
        self.refresh_find(false, cx);
        self.sync_prompt(window, cx);
        cx.notify();
    }
}
