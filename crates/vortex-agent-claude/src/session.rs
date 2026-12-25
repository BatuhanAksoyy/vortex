use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
};
use vortex_sys::NoConsole as _;

use anyhow::Context as _;
use async_process::{Child, ChildStdin, Command, Stdio};
use futures::{AsyncBufReadExt as _, AsyncWriteExt as _, StreamExt as _, io::BufReader, stream};
use serde_json::Value;
use vortex_agent::{
    AgentBackend, AgentEvent, HookEdit, OneShot, PastMessage, PastSession, Pending, Session,
    SessionCommand, SessionSpec, SignIn, SkillState,
};

use crate::{
    cli_edit::CliEditor, control, exit, history, outgoing, sign_in, tool_server,
    translate::Translator,
};

pub(crate) const ARGS: &[&str] = &[
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
    // Subagents' text is shown under the call that started them.
    "--forward-subagent-text",
    "--permission-prompt-tool",
    "stdio",
    // The composer offers the message the user is likely to send next.
    "--prompt-suggestions",
    // Without it the CLI sends no words of the model's thinking.
    "--thinking-display",
    "summarized",
];

pub(crate) use vortex_agent::PARENT_SESSION_VARS;

/// Claude Code's switch for loading MCP tools' schemas only when asked for.
const TOOL_SEARCH: &str = "ENABLE_TOOL_SEARCH";
const SUBAGENT_MODEL: &str = "CLAUDE_CODE_SUBAGENT_MODEL";
/// Without it the model is only for subagents that name none, and leaves
/// out the CLI's own Explore and Plan.
const SUBAGENT_MODEL_FOR_ALL: &str = "CLAUDE_CODE_SUBAGENT_MODEL_FORCE";

pub struct ClaudeBackend {
    program: vortex_agent::Program,
    /// Where the CLI stores conversations; `None` when there is no home
    /// directory to find it in.
    config: Option<PathBuf>,
    /// The processes this backend started, which keep the CLI's record of
    /// an open conversation too but are not another client.
    children: RefCell<HashSet<u32>>,
    /// Whether sessions get Claude in Chrome, the user's own browser; read
    /// as each one starts.
    chrome: Rc<Cell<bool>>,
    /// The model every subagent runs on; empty leaves it to the CLI. Read
    /// as each session starts.
    subagent_model: Rc<RefCell<String>>,
}

impl ClaudeBackend {
    pub fn new(program: impl Into<vortex_agent::Program>) -> Self {
        Self {
            program: program.into(),
            config: history::config_dir(),
            children: RefCell::default(),
            chrome: Rc::default(),
            subagent_model: Rc::default(),
        }
    }

    /// Starts sessions with Claude in Chrome while `chrome` holds `true`.
    #[must_use]
    pub fn with_chrome(mut self, chrome: Rc<Cell<bool>>) -> Self {
        self.chrome = chrome;
        self
    }

    #[must_use]
    pub fn with_subagent_model(mut self, model: Rc<RefCell<String>>) -> Self {
        self.subagent_model = model;
        self
    }

    /// Reads stored conversations from `config` instead of the CLI's own
    /// directory.
    #[must_use]
    pub fn with_config_dir(mut self, config: PathBuf) -> Self {
        self.config = Some(config);
        self
    }

    fn project_dirs(&self, cwd: &Path) -> Vec<PathBuf> {
        self.config
            .as_deref()
            .map_or_else(Vec::new, |config| history::project_dirs(config, cwd))
    }

    /// The CLI as `spec` starts it.
    fn command(&self, spec: &SessionSpec) -> Command {
        let mut command = Command::new(self.program.path());
        command.no_console();
        command.args(ARGS);
        // Lets the user switch to bypassing permissions later; it does not
        // turn it on. The CLI refuses the switch without it.
        command.arg("--allow-dangerously-skip-permissions");
        // The CLI goes by its own "Enabled by default" only in a terminal and
        // in VS Code; any other program has to ask for Chrome.
        if self.chrome.get() {
            command.arg("--chrome");
        }
        if let Some(model) = &spec.model {
            command.args(["--model", model]);
        }
        if let Some(mode) = spec.mode {
            command.args(["--permission-mode", control::mode_name(mode)]);
        }
        if let Some(effort) = spec.effort {
            command.args(["--effort", control::effort_name(effort)]);
        }
        if let Some(session_id) = &spec.resume {
            command.args(["--resume", session_id]);
            if spec.fork {
                command.arg("--fork-session");
            }
        }
        command
    }
}

impl AgentBackend for ClaudeBackend {
    fn name(&self) -> &'static str {
        "claude"
    }

    fn aside(&self, text: &str) -> String {
        vortex_agent::aside(
            "hand the task below to a subagent with the Agent tool and run_in_background true",
            text,
        )
    }

    fn spawn(&self, spec: SessionSpec) -> anyhow::Result<Session> {
        let mut command = self.command(&spec);
        let (mut extra, prompt) =
            tool_server::session_args(spec.tools.as_ref(), spec.handoff.as_deref(), cfg!(windows))?;
        control::add_boosts(&mut extra, spec.boosts);
        command.args(extra);
        let resumed = spec
            .resume
            .clone()
            .map(|id| (self.project_dirs(&spec.cwd), id));
        let editor = CliEditor {
            program: self.program.path(),
            cwd: spec.cwd.clone(),
            env: spec.env.clone(),
        };
        command
            .current_dir(&spec.cwd)
            .envs(spec.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for var in PARENT_SESSION_VARS {
            command.env_remove(var);
        }
        // Vortex's tools then cost their names until the model looks one
        // up, not their whole schemas in every turn; the user's own choice
        // in the environment stands.
        if std::env::var_os(TOOL_SEARCH).is_none() {
            command.env(TOOL_SEARCH, "true");
        }
        let subagents = self.subagent_model.borrow();
        if !subagents.is_empty() {
            command.env(SUBAGENT_MODEL, subagents.as_str());
            command.env(SUBAGENT_MODEL_FOR_ALL, "1");
        }
        let child = command
            .spawn()
            .with_context(|| format!("cannot start {}", self.program.path().display()))?;
        let pid = child.id();
        self.children.borrow_mut().insert(pid);
        let (event_tx, events) = async_channel::unbounded();
        let (commands, command_rx) = async_channel::unbounded();
        Ok(Session {
            pid: Some(pid),
            events,
            commands,
            driver: Box::pin(async move {
                let _prompt = prompt;
                if let Some((dirs, id)) = resumed {
                    recall_cache(&event_tx, &dirs, &id).await;
                }
                drive(child, editor, event_tx, command_rx).await;
            }),
        })
    }

    fn past_sessions(&self, cwd: &Path) -> Pending<Vec<PastSession>> {
        let dirs = self.project_dirs(cwd);
        let config = self.config.clone();
        let own = self.children.borrow().clone();
        Box::pin(async move {
            let mut sessions = history::list(&dirs)?;
            let open = config.map_or_else(Default::default, |config| {
                history::open_elsewhere(&config, &own)
            });
            for session in &mut sessions {
                session.open_elsewhere = open.contains(&session.id);
            }
            Ok(sessions)
        })
    }

    fn past_messages(&self, cwd: &Path, session_id: &str) -> Pending<Vec<PastMessage>> {
        let dirs = self.project_dirs(cwd);
        let session_id = session_id.to_owned();
        Box::pin(async move { history::read(&dirs, &session_id) })
    }

    fn sign_in(&self, env: Vec<(String, String)>) -> anyhow::Result<SignIn> {
        sign_in::start(&self.program.path(), env)
    }

    fn ask_once(&self, ask: OneShot) -> Pending<String> {
        Box::pin(crate::one_shot::ask(self.program.path(), ask))
    }

    fn ask_usage(&self, env: Vec<(String, String)>) -> Pending<vortex_agent::Usage> {
        Box::pin(crate::usage_ask::ask(self.program.path(), env))
    }

    fn harness_settings(&self, cwd: &Path) -> Pending<vortex_agent::HarnessSettings> {
        Box::pin(crate::settings_ask::read(
            self.program.path(),
            cwd.to_path_buf(),
        ))
    }

    fn set_harness_setting(
        &self,
        _cwd: &Path,
        key: String,
        value: Option<serde_json::Value>,
    ) -> Pending<()> {
        Box::pin(async move { crate::settings_ask::write(&key, value) })
    }
}

enum Input {
    Line(String),
    Command(SessionCommand),
    /// stdout closed: the process is exiting.
    OutputClosed,
    /// The session owner dropped its command sender.
    OwnerGone,
}

async fn drive(
    mut child: Child,
    editor: CliEditor,
    events: async_channel::Sender<AgentEvent>,
    commands: async_channel::Receiver<SessionCommand>,
) {
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return;
    };
    let lines = BufReader::new(stdout)
        .lines()
        .filter_map(|line| async move { line.ok() })
        .map(Input::Line)
        .chain(stream::iter([Input::OutputClosed]));
    let commands = commands
        .map(Input::Command)
        .chain(stream::iter([Input::OwnerGone]));
    let mut inputs = std::pin::pin!(stream::select(lines, commands));
    let mut translator = Translator::default();
    let session = async {
        let mut written = write(&mut stdin, &outgoing::initialize()).await;
        while written.is_ok() {
            match inputs.next().await {
                Some(Input::Line(line)) => send_all(&events, translator.on_line(&line)).await,
                Some(Input::Command(command)) => {
                    let command = edit(&editor, &translator, &events, command).await;
                    written = forward(&mut stdin, &mut translator, command).await;
                }
                Some(Input::OwnerGone) => {
                    let _ = child.kill();
                    break;
                }
                Some(Input::OutputClosed) | None => break,
            }
        }
        drop(stdin);
    };
    let stderr_tail = exit::read_tail(stderr);
    let ((), stderr_tail) = futures::future::join(session, stderr_tail).await;
    let error = exit::error(&mut child, &stderr_tail).await;
    let _ = events.send(AgentEvent::Exited { error }).await;
}

/// Reports how the resumed conversation's last request was cached, and what
/// the conversation spent. Read in
/// the driver, off the UI thread: a long conversation's file is large.
async fn recall_cache(events: &async_channel::Sender<AgentEvent>, dirs: &[PathBuf], id: &str) {
    if let Some((tokens, at)) = history::last_prompt_tokens(dirs, id) {
        let _ = events
            .send(AgentEvent::PastPromptTokens { tokens, at })
            .await;
    }
    if let Some(spent) = history::spent(dirs, id) {
        let _ = events.send(AgentEvent::SpentTokens(spent)).await;
    }
}

/// Runs the edit `command` asks for, if any, and returns what to send the
/// CLI: a fresh listing after an edit, so the change shows. Awaited inside
/// the driver loop: the CLI's output waits in the pipe meanwhile, and an
/// edit takes a moment.
async fn edit(
    editor: &CliEditor,
    translator: &Translator,
    events: &async_channel::Sender<AgentEvent>,
    command: SessionCommand,
) -> SessionCommand {
    match command {
        SessionCommand::SetSkillState { name, state } => {
            edit_skill(editor, translator, events, name, state).await;
            SessionCommand::RefreshSkills
        }
        SessionCommand::EditHook(edit) => {
            edit_hook(editor, translator, events, &edit).await;
            SessionCommand::RefreshHooks
        }
        command => command,
    }
}

async fn edit_skill(
    editor: &CliEditor,
    translator: &Translator,
    events: &async_channel::Sender<AgentEvent>,
    name: String,
    state: SkillState,
) {
    let edit = translator.skill_edit(&name, state);
    if let Err(error) = editor.run("edit-skill-overrides", &edit).await {
        let _ = events
            .send(AgentEvent::SkillStateFailed { name, error })
            .await;
    }
}

async fn edit_hook(
    editor: &CliEditor,
    translator: &Translator,
    events: &async_channel::Sender<AgentEvent>,
    edit: &HookEdit,
) {
    let error = editor
        .run("edit-hook", &translator.hook_edit(edit))
        .await
        .err();
    let _ = events.send(AgentEvent::HookEdited { error }).await;
}

async fn forward(
    stdin: &mut ChildStdin,
    translator: &mut Translator,
    command: SessionCommand,
) -> std::io::Result<()> {
    match translator.on_command(command) {
        Some(message) => write(stdin, &message).await,
        None => Ok(()),
    }
}

async fn send_all(events: &async_channel::Sender<AgentEvent>, batch: Vec<AgentEvent>) {
    for event in batch {
        let _ = events.send(event).await;
    }
}

pub(crate) async fn write(stdin: &mut ChildStdin, message: &Value) -> std::io::Result<()> {
    let mut line = message.to_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).await?;
    stdin.flush().await
}
