//! What the phone asks of a session beyond watching and writing to it:
//! changing its model, effort, mode or account, stopping it, answering its
//! questions and starting another. The chat checks each against its own
//! lists; whatever it refuses comes back to the phone as a note saying why.

use gpui_kit::{AnyWindowHandle, Context, EntityId};
use vortex_chat::{
    RemoteChoice, RemoteControls, RemoteHarnessAccounts, RemoteMeter, RemoteQuestion,
};
use vortex_remote::{
    AccountUsage, Choice, Command, Controls, FromPhone, Harness, HarnessAccounts, Meter,
    ModelChoice, Question, ToPhone,
};

use super::Hub;

/// The phone asked for a session in the project of one it watches.
pub struct StartSession {
    pub window: AnyWindowHandle,
    pub from: EntityId,
    pub harness: String,
    pub account: Option<String>,
}

impl gpui_kit::EventEmitter<StartSession> for Hub {}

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
        value: meter.value,
        percent: meter.percent,
        notes: meter.notes,
    }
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
        modes: own.modes.into_iter().map(choice).collect(),
        account: own.account,
        accounts: own.accounts.into_iter().map(choice).collect(),
        running: own.running,
        working: own.working,
        started_at: (own.started_at != 0).then_some(own.started_at),
        limit: own.limit,
        waiting: own.waiting.into_iter().map(choice).collect(),
        harnesses: own
            .harnesses
            .into_iter()
            .map(|harness| Harness {
                id: harness.id,
                name: harness.name,
                accounts: harness.accounts.into_iter().map(choice).collect(),
            })
            .collect(),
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
        if let Some(connection) = &self.remote {
            connection.remote.send(ToPhone::Refused { text });
        }
    }

    /// Does what `message` asks of a session, if the chat allows it.
    pub(super) fn on_control(&mut self, message: FromPhone, cx: &mut Context<Self>) {
        let refused = match message {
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
            FromPhone::Stop { session } => self.with_chat(&session, cx, |chat, window, cx| {
                chat.remote_stop(window, cx)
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
            FromPhone::NewSession {
                from,
                harness,
                account,
            } => self.start_session(&from, harness, account, cx),
            // Watching, writing and allowing are the hub's own.
            FromPhone::Watch { .. }
            | FromPhone::Send { .. }
            | FromPhone::Answer { .. }
            | FromPhone::Attach { .. }
            | FromPhone::Picture { .. }
            | FromPhone::Earlier { .. }
            | FromPhone::Subagent { .. }
            | FromPhone::History { .. }
            | FromPhone::Processes { .. }
            | FromPhone::Commit { .. } => Ok(()),
        };
        if let Err(text) = refused {
            self.refuse(text);
        }
        // The chat's settings changed, or the phone should see them as they were.
        self.forget_watched_settings();
        self.changed(cx);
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

    /// Asks the workspace of the window to start a session in the project of
    /// `from`: only on a harness and an account that session offers.
    fn start_session(
        &mut self,
        from: &str,
        harness: String,
        account: String,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (chat, window) = self
            .chat_of(from, cx)
            .ok_or_else(|| "That session is gone.".to_owned())?;
        let offered = chat.read(cx).remote_controls(cx).harnesses;
        let found = offered
            .iter()
            .find(|offered| offered.id == harness)
            .ok_or("Vortex does not offer that harness.")?;
        let account = (!account.is_empty()).then_some(account);
        if let Some(account) = &account
            && !found.accounts.iter().any(|added| &added.id == account)
        {
            return Err("That account is not one added for that harness.".to_owned());
        }
        let Some(tracked) = self.find(from) else {
            return Err("That session is gone.".to_owned());
        };
        cx.emit(StartSession {
            window,
            from: tracked.panel.entity_id(),
            harness,
            account,
        });
        Ok(())
    }
}
