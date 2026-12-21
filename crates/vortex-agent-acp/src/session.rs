use std::path::Path;

use anyhow::{Context as _, bail};
use async_process::{Child, ChildStdin, Stdio};
use futures::{AsyncBufReadExt as _, AsyncReadExt as _, StreamExt as _, io::BufReader, stream};
use vortex_agent::{
    AgentBackend, AgentEvent, Features, PastMessage, PastSession, Pending, Program, Provider,
    Session, SessionCommand, SessionSpec, SignIn,
};

use crate::{
    Agent,
    client::{self, write},
    config, history, providers,
    translate::{Start, Step, Translator},
};

const STDERR_TAIL_BYTES: usize = 4096;

pub struct AcpBackend {
    agent: Agent,
    program: Program,
}

impl AcpBackend {
    #[must_use]
    pub fn new(agent: Agent, program: impl Into<Program>) -> Self {
        Self {
            agent,
            program: program.into(),
        }
    }
}

impl AgentBackend for AcpBackend {
    fn name(&self) -> &'static str {
        self.agent.name()
    }

    fn spawn(&self, mut spec: SessionSpec) -> anyhow::Result<Session> {
        spec.mode = spec.mode.filter(|mode| self.supports_mode(*mode));
        let prepared = config::prepare(self.agent, &mut spec)?;
        let program = self.program.path();
        let child = client::command(&program, &spec.cwd, spec.env)
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("cannot start {}", program.display()))?;
        let start = Start {
            agent: self.agent,
            instructions: prepared.instructions,
            cwd: spec.cwd.to_string_lossy().into_owned(),
            model: spec.model,
            effort: spec.effort,
            mode: spec.mode.unwrap_or_default(),
            resume: spec.resume,
            tools: spec.tools,
        };
        let pid = child.id();
        let (event_tx, events) = async_channel::unbounded();
        let (commands, command_rx) = async_channel::unbounded();
        Ok(Session {
            pid: Some(pid),
            events,
            commands,
            driver: Box::pin(drive(
                child,
                (Translator::new(start), prepared.file),
                event_tx,
                command_rx,
            )),
        })
    }

    fn sign_in(&self, _: Vec<(String, String)>) -> anyhow::Result<SignIn> {
        bail!(
            "Sign in to {} before starting a session",
            self.agent.title()
        )
    }

    fn past_sessions(&self, cwd: &Path) -> Pending<Vec<PastSession>> {
        let (agent, program, cwd) = (self.agent, self.program.path(), cwd.to_owned());
        Box::pin(async move { history::list(agent, &program, &cwd).await })
    }

    fn past_messages(&self, cwd: &Path, id: &str) -> Pending<Vec<PastMessage>> {
        let (agent, program) = (self.agent, self.program.path());
        let (cwd, id) = (cwd.to_owned(), id.to_owned());
        Box::pin(async move { history::read(agent, &program, &cwd, &id).await })
    }

    fn supports_accounts(&self) -> bool {
        false
    }

    fn providers(&self) -> Pending<Vec<Provider>> {
        let program = self.program.path();
        if self.agent == Agent::Antigravity {
            return Box::pin(async { Ok(Vec::new()) });
        }
        Box::pin(async move { providers::list(&program).await })
    }

    fn connect_provider(&self, provider: Provider) -> anyhow::Result<SignIn> {
        if self.agent == Agent::Antigravity {
            bail!("Antigravity signs in with its own command");
        }
        Ok(providers::connect(self.program.path(), provider))
    }

    fn sign_in_command(&self) -> Option<String> {
        // Single quotes keep a path with spaces whole; none of the
        // characters inside them is special to the shell.
        let path = self.program.path().to_string_lossy().replace('\'', "'\\''");
        let login = match self.agent {
            Agent::OpenCode => "auth login",
            Agent::Antigravity => "acp --login",
        };
        Some(format!("'{path}' {login}"))
    }

    fn supports_mode(&self, mode: vortex_agent::PermissionMode) -> bool {
        self.agent.supports_mode(mode)
    }

    fn shows_default_effort(&self) -> bool {
        true
    }

    fn features(&self) -> Features {
        Features {
            ultracode: false,
            skills_and_hooks: false,
            prompt_cache: false,
        }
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
    launch: (Translator, Option<tempfile::NamedTempFile>),
    events: async_channel::Sender<AgentEvent>,
    commands: async_channel::Receiver<SessionCommand>,
) {
    let (mut translator, _instructions) = launch;
    let title = translator.start.agent.title();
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
    let mut refused = None;
    // Ended by Vortex itself, so its end is no error.
    let mut left = false;
    let session = async {
        let mut written = write(&mut stdin, &translator.begin()).await;
        while written.is_ok() {
            let step = match inputs.next().await {
                Some(Input::Line(line)) => translator.on_line(&line),
                Some(Input::Command(command)) => translator.on_command(command),
                Some(Input::OwnerGone) => {
                    left = true;
                    let _ = child.kill();
                    break;
                }
                Some(Input::OutputClosed) | None => break,
            };
            if step.exit.is_some() {
                refused = step.exit;
                let _ = child.kill();
                break;
            }
            written = apply(&mut stdin, &events, step).await;
        }
        drop(stdin);
    };
    let stderr_tail = read_tail(stderr);
    let ((), stderr_tail) = futures::future::join(session, stderr_tail).await;
    let error = match refused {
        Some(error) => Some(error),
        None if left => None,
        None => exit_error(&mut child, title, &stderr_tail).await,
    };
    let _ = events.send(AgentEvent::Exited { error }).await;
}

async fn apply(
    stdin: &mut ChildStdin,
    events: &async_channel::Sender<AgentEvent>,
    step: Step,
) -> std::io::Result<()> {
    for event in step.events {
        let _ = events.send(event).await;
    }
    for message in &step.out {
        write(stdin, message).await?;
    }
    Ok(())
}

async fn read_tail(stderr: async_process::ChildStderr) -> String {
    let mut text = String::new();
    let _ = BufReader::new(stderr).read_to_string(&mut text).await;
    let start = text.len().saturating_sub(STDERR_TAIL_BYTES);
    let start = (start..text.len())
        .find(|&ix| text.is_char_boundary(ix))
        .unwrap_or(text.len());
    text[start..].trim().to_owned()
}

/// `None` for a clean exit.
async fn exit_error(child: &mut Child, title: &str, stderr_tail: &str) -> Option<String> {
    let status = match child.status().await {
        Ok(status) => status,
        Err(error) => return Some(format!("cannot read exit status: {error}")),
    };
    if status.success() {
        return None;
    }
    if stderr_tail.is_empty() {
        Some(format!("{title} exited with {status}"))
    } else {
        Some(stderr_tail.to_owned())
    }
}
