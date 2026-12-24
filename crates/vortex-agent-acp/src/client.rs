use std::path::Path;
use vortex_sys::NoConsole as _;

use anyhow::{Context as _, bail};
use async_process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use futures::{
    AsyncBufReadExt as _, AsyncWriteExt as _, StreamExt as _,
    io::{BufReader, Lines},
};
use serde_json::{Value, json};

use crate::{
    Agent,
    rpc::{self, Incoming},
};

pub fn command(program: &Path, cwd: &Path, env: Vec<(String, String)>) -> Command {
    let mut command = Command::new(program);
    command.no_console();
    command
        .arg("acp")
        .current_dir(cwd)
        .envs(env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true);
    for var in vortex_agent::PARENT_SESSION_VARS {
        command.env_remove(var);
    }
    command
}

pub struct Client {
    title: &'static str,
    _child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    next_id: i64,
}

impl Client {
    pub async fn start(agent: Agent, program: &Path, cwd: &Path) -> anyhow::Result<Self> {
        let mut child = command(program, cwd, Vec::new())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("cannot start {}", program.display()))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            bail!("cannot open {}'s stdio", agent.title());
        };
        let mut client = Self {
            title: agent.title(),
            _child: child,
            stdin,
            lines: BufReader::new(stdout).lines(),
            next_id: 1,
        };
        client
            .request("initialize", rpc::initialize_params(), |_| {})
            .await?;
        Ok(client)
    }

    pub async fn request(
        &mut self,
        method: &str,
        params: Value,
        mut update: impl FnMut(Value),
    ) -> anyhow::Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        write(&mut self.stdin, &rpc::request(id, method, params)).await?;
        while let Some(line) = self.lines.next().await {
            match Incoming::parse(&line?) {
                Some(Incoming::Response {
                    id: answered,
                    result,
                }) if id == answered => {
                    return result
                        .map_err(|refusal| anyhow::Error::msg(refusal.message))
                        .with_context(|| format!("{} refused {method}", self.title));
                }
                Some(Incoming::Notification { method, mut params })
                    if method == "session/update" =>
                {
                    update(params["update"].take());
                }
                Some(Incoming::Request { id, .. }) => {
                    write(
                        &mut self.stdin,
                        &rpc::response(id, json!({"outcome": {"outcome": "cancelled"}})),
                    )
                    .await?;
                }
                _ => {}
            }
        }
        bail!("{} ended before answering {method}", self.title)
    }
}

pub async fn write(stdin: &mut ChildStdin, message: &Value) -> std::io::Result<()> {
    let mut line = message.to_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).await?;
    stdin.flush().await
}
