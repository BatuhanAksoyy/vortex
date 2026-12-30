//! The agent process behind the chat: starting it, folding its events in,
//! and the commands the composer sends (model, mode, effort, context usage).

use std::time::{Duration, SystemTime};

use gpui_kit::prelude::*;
use gpui_kit::{Context, Window};
use vortex_agent::{AgentEvent, Boosts, Effort, SessionCommand, SessionSpec, ToolServer};

use super::{ChatView, LiveSession, history::Said};
use crate::agent_state::AgentState;

/// How long after a limit's reset time it is lifted: what waits for it is
/// sent then, and a clock a little ahead of the agent's would have it refused.
const LATE: Duration = Duration::from_secs(5);

impl ChatView {
    /// Gives the chat's agent Vortex's tools from its next process on; call it
    /// before the first, which starts once the chat is made.
    pub fn set_tools(&mut self, server: ToolServer) {
        self.agent.tools = Some(server);
    }

    /// Whether Vortex commits for the agent, and what the agent is told of
    /// commit messages, from its next process on.
    pub fn set_commit_rules(&mut self, commits: bool, directives: Vec<String>) {
        if let Some(tools) = &mut self.agent.tools {
            tools.commits = commits;
            tools.commit_directives = directives;
        }
    }

    /// Whether a usage limit stops messages now.
    #[must_use]
    pub fn is_limited(&self) -> bool {
        self.agent.limit_at(SystemTime::now()).is_some()
    }

    /// Waits for the limit's reset time, then lifts it and asks for fresh
    /// usage. A limit without a reset time lasts until the agent reports
    /// otherwise.
    pub(super) fn sync_limit_timer(&mut self, cx: &mut Context<Self>) {
        let wait = self
            .agent
            .limit_at(SystemTime::now())
            .and_then(|limited| limited.until)
            .and_then(|until| until.duration_since(SystemTime::now()).ok());
        self.limit.timer = wait.map(|wait| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait + LATE).await;
                let _ = this.update(cx, Self::end_limit);
            })
        });
    }

    pub(super) fn end_limit(&mut self, cx: &mut Context<Self>) {
        self.agent.end_limit();
        self.after_limit(cx);
        self.refresh_usage(cx);
        cx.notify();
    }

    /// Sends `command` to the running process; `false` if there is none.
    pub(super) fn send_command(&self, command: SessionCommand) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.commands.try_send(command).is_ok())
    }

    /// The running session's command channel, starting a session if needed.
    pub(crate) fn ensure_session(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Sender<SessionCommand>> {
        self.cli.deferred = false;
        self.cli.unshown = false;
        if self.session.is_none() {
            match self.start_session(window, cx) {
                Ok(session) => {
                    // A new process says its own version; until then the last
                    // one's, maybe another harness's, would count as behind.
                    self.cli.version = None;
                    self.session = Some(session);
                }
                Err(error) if crate::agent_setup::is_not_found(&error) => {
                    self.cli_missing(cx);
                    return None;
                }
                Err(error) => {
                    let change = self.transcript.apply(AgentEvent::Exited {
                        error: Some(format!("{error:#}")),
                    });
                    self.apply_change(change, cx);
                    return None;
                }
            }
        }
        self.session
            .as_ref()
            .map(|session| session.commands.clone())
    }

    fn start_session(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<LiveSession> {
        let resumed = self
            .conversation
            .as_ref()
            .filter(|it| it.said != Said::Nothing);
        let session = self.backend.spawn(SessionSpec {
            cwd: self.cwd.clone(),
            env: self
                .account
                .as_deref()
                .map_or_else(Vec::new, |id| self.accounts.read(cx).env(id)),
            model: self.agent.chosen_model().map(str::to_owned),
            mode: self.agent.start_mode(),
            effort: if self.agent.boosts.ultracode {
                Some(Effort::Xhigh)
            } else {
                self.agent.start_effort()
            },
            boosts: self.agent.boosts,
            resume: resumed.map(|conversation| conversation.id.clone()),
            fork: resumed.is_some_and(|conversation| conversation.fork),
            tools: self.agent.tools.clone(),
            handoff: self.handoff.clone(),
        })?;
        let events = session.events;
        let events_task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv().await
                && this
                    .update_in(cx, |this, window, cx| this.on_event(event, window, cx))
                    .is_ok()
            {}
        });
        let account = self.account.as_deref();
        Ok(LiveSession {
            renewals: account.map_or(0, |id| self.accounts.read(cx).renewals(id)),
            pid: session.pid,
            commands: session.commands,
            driver: Some(cx.background_spawn(session.driver)),
            _events: events_task,
        })
    }

    /// Keeps the id the agent stores the conversation under. A turn's end
    /// is when the CLI has saved the conversation again.
    fn follow_session(&mut self, event: &AgentEvent, cx: &mut Context<Self>) {
        match event {
            AgentEvent::Started {
                session_id,
                cli_version,
                ..
            } => {
                self.cli.version.clone_from(cli_version);
                // A copy of a conversation keeps its name until listed.
                let conversation = self.conversation.get_or_insert_default();
                conversation.id.clone_from(session_id);
                conversation.fork = false;
            }
            AgentEvent::TurnEnded(outcome) => {
                let completed = *outcome == vortex_agent::TurnOutcome::Completed;
                cx.emit(super::ChatEvent::TurnEnded { completed });
            }
            _ => return,
        }
        cx.emit(super::ChatEvent::SessionChanged);
    }

    /// Keeps what the agent will not store.
    fn keep_note(&mut self, event: &AgentEvent) {
        match event {
            AgentEvent::Started { session_id, .. } => self.kept.follow(session_id),
            AgentEvent::ConversationReset => self.kept.clear(),
            _ => self.kept.record(event),
        }
    }

    /// Writes down what a turn or recap that ended left, and that a turn
    /// started.
    pub(super) fn write_notes(&mut self, ended: bool, cx: &mut Context<Self>) {
        let running = self.status() == crate::transcript::Status::Running;
        if !self.kept.set_running(running) && !ended {
            return;
        }
        if let Some((path, contents)) = self.kept.take_changes() {
            cx.background_spawn(async move { write_kept(&path, &contents) })
                .detach();
        }
    }

    /// Times what a report makes expire: a usage limit, the prompt cache.
    pub(super) fn start_timers(&mut self, event: &AgentEvent, cx: &mut Context<Self>) {
        self.count_share(event, cx);
        match event {
            AgentEvent::Ready(_) => self.remember_usage(cx),
            AgentEvent::Usage(_) => {
                self.remember_usage(cx);
                self.sync_limit_timer(cx);
                let running = self.status() == crate::transcript::Status::Running;
                self.limit.cut |= running && self.is_limited();
                self.after_limit(cx);
            }
            AgentEvent::TurnEnded(_) => {
                self.limit.cut |= self.is_limited();
                self.reader.answers.forget();
            }
            AgentEvent::PromptTokens(_) | AgentEvent::PastPromptTokens { .. } => {
                self.sync_cache_timer(cx);
            }
            _ => {}
        }
    }

    /// A turn the agent starts by itself, such as one taking a subagent's
    /// report, is announced like one the user started.
    fn fold_into_transcript(&mut self, event: AgentEvent, cx: &mut Context<Self>) {
        let was_running = self.status() == crate::transcript::Status::Running;
        let change = self.transcript.apply(event);
        self.apply_change(change, cx);
        if !was_running && self.status() == crate::transcript::Status::Running {
            cx.emit(super::ChatEvent::TurnStarted);
        }
    }

    fn apply_agent_state(&mut self, event: &AgentEvent, cx: &mut Context<Self>) {
        let choices = (self.agent.start_mode(), self.agent.start_effort());
        if let Some(command) = self.agent.restore_choice(event) {
            self.send_command(command);
        }
        if self.agent.apply(event) {
            cx.notify();
        }
        if matches!(event, AgentEvent::McpServers(_)) {
            self.mcp_changing = None;
        }
        if (self.agent.start_mode(), self.agent.start_effort()) != choices {
            cx.emit(super::ChatEvent::ChoicesChanged);
        }
    }

    fn on_event(&mut self, event: AgentEvent, window: &mut Window, cx: &mut Context<Self>) {
        for command in AgentState::refreshes_after(&event) {
            if *command == SessionCommand::RefreshUsage {
                self.refresh_usage(cx);
            } else {
                self.send_command(command.clone());
            }
        }
        self.apply_agent_state(&event, cx);
        let Some(event) = self.hold_warning(event, cx) else {
            return;
        };
        let exited = matches!(event, AgentEvent::Exited { .. });
        self.note(&event, exited, cx);
        let sleep = super::sleep::Signal::of(&event);
        let turn_ended = matches!(event, AgentEvent::TurnEnded(_));
        let turn_ran = self.status() == crate::transcript::Status::Running;
        self.update_suggestion(&event, window, cx);
        if event == AgentEvent::ConversationReset {
            self.toggled.clear();
            self.scroller
                .update(cx, |scroller, cx| scroller.reset(1, cx));
        }
        let told = turn_ended || matches!(event, AgentEvent::Recap(_));
        self.fold_into_transcript(event, cx);
        self.write_notes(told, cx);
        if exited {
            self.session = None;
        }
        self.sync_prompt(window, cx);
        self.follow_sleep(sleep, cx);
        if turn_ended {
            self.after_turn(turn_ran, window, cx);
        }
        if turn_ended || exited {
            self.send_waiting(exited, window, cx);
        }
    }

    /// What the chat keeps of an event beside its transcript.
    fn note(&mut self, event: &AgentEvent, exited: bool, cx: &mut Context<Self>) {
        self.follow_session(event, cx);
        if !exited {
            self.settle();
        }
        self.keep_note(event);
        self.start_timers(event, cx);
        self.update_skills(event, cx);
        self.update_hooks(event, cx);
    }

    /// What waits for a turn to end: a restart onto a newer CLI, a recap,
    /// an added account.
    fn after_turn(&mut self, turn_ran: bool, window: &mut Window, cx: &mut Context<Self>) {
        // The model the user last worked with, picked here or kept by the
        // conversation they reopened, is the one the next chat starts on.
        // Claude's `default` alias would only say to take the default.
        let model = self.agent.selected_model().map(|option| option.id.clone());
        if let Some(model) = model.filter(|id| turn_ran && id != "default") {
            crate::LastModels::remember(self.backend.name(), &model, cx);
        }
        if let Some(reason) = self.cli.restart_due.take() {
            self.restart_process(reason, window, cx);
        }
        self.recap_due(turn_ran, window, cx);
        self.watch_for_idle_compact(window, cx);
        self.leave_removed_account(window, cx);
        self.adopt_added_account(window, cx);
    }
}

pub(super) fn write_kept(path: &std::path::Path, contents: &[u8]) {
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, contents));
    if let Err(error) = written {
        log::warn!(
            "cannot keep the session's notes in {}: {error}",
            path.display()
        );
    }
}

/// Which CLI the chat's process runs, and whether it moves to a newer one.
#[derive(Default)]
pub(super) struct CliRun {
    pub(super) deferred: bool,
    /// Reopened behind another tab: its process starts once it is shown, or
    /// a message is sent.
    pub(super) unshown: bool,
    version: Option<String>,
    /// Asked to move while a turn ran; it moves once the turn ends.
    restart_due: Option<&'static str>,
}

impl ChatView {
    /// The version of the CLI the chat's process runs, once it said.
    #[must_use]
    pub fn cli_version(&self) -> Option<&str> {
        self.session.as_ref().and(self.cli.version.as_deref())
    }

    /// Moves the conversation onto the CLI installed now: the process
    /// restarts and resumes it, at once or when the turn under way ends.
    pub fn restart_on_new_cli(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.restart_when_idle("Restarted on the updated CLI", window, cx);
    }

    pub(super) fn restart_when_idle(
        &mut self,
        reason: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.session.is_none() {
            return;
        }
        if self.status() == crate::transcript::Status::Running {
            self.cli.restart_due = Some(reason);
            return;
        }
        self.restart_process(reason, window, cx);
    }

    /// Turns fast mode or ultracode on or off. A process takes them when it
    /// starts, so a running one is replaced and resumes the conversation;
    /// not while a turn runs, which that would cut off.
    pub fn set_boosts(&mut self, boosts: Boosts, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent.boosts == boosts || self.status() == crate::transcript::Status::Running {
            return;
        }
        self.agent.set_boosts(boosts);
        if self.session.is_some() {
            let notice = match (boosts.fast, boosts.ultracode) {
                (true, true) => "Fast mode and ultracode on",
                (true, false) => "Fast mode on",
                (false, true) => "Ultracode on",
                (false, false) => "Fast mode and ultracode off",
            };
            self.restart_process(notice, window, cx);
        }
        cx.notify();
    }

    fn restart_process(&mut self, notice: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.cli.restart_due = None;
        self.session = None;
        let change = self.transcript.push_notice(notice.to_owned());
        self.apply_change(change, cx);
        self.ensure_session(window, cx);
        cx.notify();
    }
}
