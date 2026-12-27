//! What the phone asks of a session beyond watching and writing to it:
//! changing its model, effort, mode or account, stopping it, answering its
//! questions and starting another. The chat checks each against its own
//! lists; whatever it refuses comes back to the phone as a note saying why.

use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use gpui_kit::{AnyWindowHandle, Context, EntityId};
use vortex_chat::{
    RemoteChoice, RemoteControls, RemoteHarness, RemoteHarnessAccounts, RemoteMeter,
    RemoteQuestion, SignIn,
};
use vortex_remote::{
    AccountUsage, Choice, Command, Controls, FromPhone, Harness, HarnessAccounts, Meter,
    ModelChoice, Question, ToPhone,
};

use super::Hub;

/// Where a session the phone asked for starts.
pub enum Origin {
    /// In the project of this chat, and as it is set.
    Chat(EntityId),
    Folder(PathBuf),
}

/// The phone asked for a session.
pub struct StartSession {
    pub window: AnyWindowHandle,
    pub from: Origin,
    pub harness: String,
    pub sign_in: SignIn,
}

impl gpui_kit::EventEmitter<StartSession> for Hub {}

/// The phone asked to close the session of `chat`.
pub struct CloseSession {
    pub window: AnyWindowHandle,
    pub chat: EntityId,
}

impl gpui_kit::EventEmitter<CloseSession> for Hub {}

fn choice(choice: RemoteChoice) -> Choice {
    Choice {
        id: choice.id,
        name: choice.name,
        description: choice.description,
    }
}

pub(super) fn meter(meter: RemoteMeter) -> Meter {
    Meter {
        name: meter.name,
        title: meter.title,
        value: meter.value,
        percent: meter.percent,
        notes: meter.notes,
        resets_at: meter.resets_at.and_then(millis),
    }
}

/// `at` as the phone counts time: in milliseconds since the epoch.
fn millis(at: SystemTime) -> Option<u64> {
    let since = at.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// What the chat is set to, as the phone is told.
pub(super) fn controls(session: String, own: RemoteControls) -> Controls {
    Controls {
        session,
        harness: own.harness,
        model: own.model,
        models: own
            .models
            .into_iter()
            .map(|model| ModelChoice {
                id: model.id,
                name: model.name,
                description: model.description,
                efforts: model.efforts.into_iter().map(choice).collect(),
            })
            .collect(),
        effort: own.effort,
        mode: own.mode,
        mode_name: own.mode_name,
        unasked: own.unasked,
        modes: own.modes.into_iter().map(choice).collect(),
        account: own.account,
        accounts: own.accounts.into_iter().map(choice).collect(),
        running: own.running,
        working: own.working,
        started_at: (own.started_at != 0).then_some(own.started_at),
        limit: own.limit,
        limit_opens_at: own.limit_opens_at.and_then(millis),
        cut_off: own.is_cut_off,
        waiting: own.waiting.into_iter().map(choice).collect(),
        harnesses: own.harnesses.into_iter().map(harness).collect(),
    }
}

pub(super) fn harness(harness: RemoteHarness) -> Harness {
    Harness {
        id: harness.id,
        name: harness.name,
        accounts: harness.accounts.into_iter().map(choice).collect(),
    }
}

/// The agent's `/` commands, as the phone's menu is told them.
pub(super) fn commands(commands: Vec<vortex_agent::SlashCommand>) -> Vec<Command> {
    commands
        .into_iter()
        .map(|command| Command {
            name: command.name,
            description: command.description,
            hint: command.argument_hint,
            aliases: command.aliases,
        })
        .collect()
}

/// Every harness's accounts with their usage, as the phone is told.
pub(super) fn accounts(harnesses: Vec<RemoteHarnessAccounts>) -> Vec<HarnessAccounts> {
    harnesses
        .into_iter()
        .map(|harness| HarnessAccounts {
            id: harness.id,
            name: harness.name,
            accounts: harness
                .accounts
                .into_iter()
                .map(|account| AccountUsage {
                    id: account.id,
                    name: account.name,
                    detail: account.detail,
                    usual: account.usual,
                    meters: account.meters.into_iter().map(meter).collect(),
                    limit: account.limit,
                })
                .collect(),
        })
        .collect()
}

pub(super) fn questions(questions: Vec<RemoteQuestion>) -> Vec<Question> {
    questions
        .into_iter()
        .map(|question| Question {
            header: question.header,
            text: question.text,
            multi_select: question.multi_select,
            options: question.options.into_iter().map(choice).collect(),
        })
        .collect()
}

impl Hub {
    /// Tells the phone what it asked for was refused.
    pub(super) fn refuse(&self, text: String) {
        self.tell(ToPhone::Refused { text });
    }

    /// Does what `message` asks of a session, if the chat allows it.
    pub(super) fn on_control(&mut self, message: FromPhone, cx: &mut Context<Self>) {
        if let Err(text) = self.control(message, cx) {
            self.refuse(text);
        }
        // The chat's settings changed, or the phone should see them as they were.
        self.forget_watched_settings();
        self.changed(cx);
    }

    fn control(&mut self, message: FromPhone, cx: &mut Context<Self>) -> Result<(), String> {
        match message {
            FromPhone::SetModel { session, model } => {
                self.with_chat(&session, cx, |chat, _, cx| {
                    chat.remote_set_model(&model, cx)
                })
            }
            FromPhone::SetEffort { session, effort } => {
                self.with_chat(&session, cx, |chat, _, cx| {
                    chat.remote_set_effort(&effort, cx)
                })
            }
            FromPhone::SetMode { session, mode } => {
                self.with_chat(&session, cx, |chat, _, cx| chat.remote_set_mode(&mode, cx))
            }
            FromPhone::SetAccount {
                session,
                account,
                harness,
            } => self.with_chat(&session, cx, |chat, window, cx| {
                chat.remote_set_account(&harness, &account, window, cx)
            }),
            FromPhone::Unqueue { session, message } => {
                self.with_chat(&session, cx, |chat, _, cx| {
                    chat.remote_unqueue(&message, cx)
                })
            }
            FromPhone::AnswerQuestions {
                session,
                request,
                answers,
            } => self.with_chat(&session, cx, |chat, window, cx| {
                chat.remote_answer_questions(&request, answers, window, cx)
            }),
            other => self.start_or_stop(other, cx),
        }
    }

    fn start_or_stop(&mut self, message: FromPhone, cx: &mut Context<Self>) -> Result<(), String> {
        match message {
            FromPhone::Stop { session } => self.with_chat(&session, cx, |chat, window, cx| {
                chat.remote_stop(window, cx)
            }),
            FromPhone::StopAgent { session, entry } => {
                self.with_chat(&session, cx, |chat, _, cx| {
                    chat.remote_stop_agent(entry, cx)
                })
            }
            FromPhone::StopTerminal { session, number } => self.stop_terminal(&session, number, cx),
            FromPhone::NewSession {
                from,
                harness,
                account,
            } => self.start_session(&from, harness, account, cx),
            FromPhone::CloseSession { session } => self.close_session(&session, cx),
            // Watching, writing, allowing and reading are the hub's own.
            _ => Ok(()),
        }
    }

    /// Has the watched chat's settings and meters told to the phone again.
    fn forget_watched_settings(&mut self) {
        let watched = self
            .chats
            .iter_mut()
            .find(|tracked| Some(tracked.panel.entity_id()) == self.watching);
        if let Some(told) = watched.and_then(|tracked| tracked.controls.as_mut()) {
            told.forget_settings();
        }
    }

    /// Runs `change` on the chat `session` names, in its window.
    fn with_chat(
        &self,
        session: &str,
        cx: &mut Context<Self>,
        change: impl FnOnce(
            &mut vortex_chat::ChatView,
            &mut gpui_kit::Window,
            &mut Context<vortex_chat::ChatView>,
        ) -> Result<(), String>,
    ) -> Result<(), String> {
        let (chat, window) = self
            .chat_of(session, cx)
            .ok_or_else(|| "That session is gone.".to_owned())?;
        window
            .update(cx, |_, window, cx| {
                chat.update(cx, |chat, cx| change(chat, window, cx))
            })
            .map_err(|_| "Vortex's window is gone.".to_owned())?
    }

    /// Interrupts what runs in a terminal the session's agent opened.
    fn stop_terminal(
        &self,
        session: &str,
        number: u32,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let panel = self.find(session).and_then(|chat| chat.panel.upgrade());
        let tabs = panel.and_then(|panel| panel.read(cx).terminals().cloned());
        let tabs = tabs.ok_or("That terminal is closed.")?;
        tabs.update(cx, |tabs, cx| tabs.stop_from_phone(number, cx))
    }

    fn close_session(&self, session: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let chat = self.find(session).map(|chat| chat.panel.entity_id());
        let (_, window) = self.chat_of(session, cx).unzip();
        let (Some(chat), Some(window)) = (chat, window) else {
            return Err("That session is gone.".to_owned());
        };
        cx.emit(CloseSession { window, chat });
        Ok(())
    }

    /// Asks the workspace of a window to start a session where `from` says,
    /// a session or a project it offered: only on a harness and an account
    /// that is offered there.
    fn start_session(
        &mut self,
        from: &str,
        harness: String,
        account: String,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let id = self.find(from).map(|chat| chat.panel.entity_id());
        let beside = id.zip(self.chat_of(from, cx));
        let (window, from, offered) = if let Some((id, (chat, window))) = beside {
            let own = controls(String::new(), chat.read(cx).remote_controls(cx));
            (window, Origin::Chat(id), own.harnesses)
        } else {
            let (window, folder) = self
                .offered_project(from, cx)
                .ok_or("Vortex no longer has that session or project.")?;
            (window, Origin::Folder(folder), self.offered(cx).harnesses)
        };
        let found = offered
            .iter()
            .find(|offered| offered.id == harness)
            .ok_or("Vortex does not offer that harness.")?;
        let sign_in = if account.is_empty() {
            SignIn::Usual
        } else if found.accounts.iter().any(|added| added.id == account) {
            SignIn::Added(account)
        } else {
            return Err("That account is not one added for that harness.".to_owned());
        };
        cx.emit(StartSession {
            window,
            from,
            harness,
            sign_in,
        });
        Ok(())
    }
}
