//! Signing in to an `OpenCode` account through the browser, over `OpenCode`'s HTTP API.
//! `opencode api` finds the background server that holds `OpenCode`'s accounts
//! and speaks to it, so what is signed in here is what `opencode acp` uses.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context as _, bail};
use async_process::{Command, Stdio};
use serde_json::{Value, json};
use vortex_agent::{Account, Pending, Provider, SignIn};
use vortex_sys::NoConsole as _;

const POLL: Duration = Duration::from_secs(1);

/// What Vortex signs in to itself: the user's `OpenCode` account. Other
/// providers (keys, forms, codes, each its own flow) are signed in at the
/// terminal.
const ACCOUNT: &str = "opencode";

pub async fn list(program: &Path) -> anyhow::Result<Vec<Provider>> {
    let integration = api(program, "GET", &format!("/api/integration/{ACCOUNT}"), None).await?;
    let integration = &integration["data"];
    let name = integration["name"].as_str().unwrap_or("OpenCode");
    let methods = integration["methods"].as_array().into_iter().flatten();
    Ok(methods
        .filter(|method| method["type"] == "oauth")
        .filter_map(|method| method["id"].as_str())
        .map(|method| Provider {
            id: ACCOUNT.to_owned(),
            name: name.to_owned(),
            method: method.to_owned(),
        })
        .collect())
}

pub fn connect(program: PathBuf, provider: Provider) -> SignIn {
    let (page, url) = async_channel::bounded(1);
    SignIn {
        url,
        done: Box::pin(run(program, provider, page)),
    }
}

async fn run(
    program: PathBuf,
    provider: Provider,
    page: async_channel::Sender<String>,
) -> anyhow::Result<Account> {
    let base = format!("/api/integration/{}/connect/oauth", provider.id);
    let body = json!({ "methodID": provider.method }).to_string();
    let started = api(&program, "POST", &base, Some(&body)).await?;
    let attempt = &started["data"];
    let Some(id) = attempt["attemptID"].as_str() else {
        bail!("OpenCode gave no sign-in attempt");
    };
    let path = format!("{base}/{id}");
    // Only a sign-in the server finishes by itself fits here; one that asks
    // the user for a code is left to the terminal.
    if attempt["mode"] != "auto" {
        let _ = api(&program, "DELETE", &path, None).await;
        bail!(
            "{} asks for a code; add it in the terminal instead",
            provider.name
        );
    }
    let Some(address) = attempt["url"].as_str() else {
        bail!("OpenCode gave no sign-in page");
    };
    let _ = page.send(address.to_owned()).await;
    let mut attempt = Attempt {
        program: program.clone(),
        path: path.clone(),
        open: true,
    };
    wait(&program, &path).await?;
    attempt.open = false;
    Ok(Account::default())
}

/// An attempt the server holds open until it is finished or cancelled; it
/// keeps `OpenCode`'s local callback port, so dropping the sign-in (the panel
/// is closed, the user cancels) must cancel it, and a drop cannot await.
struct Attempt {
    program: PathBuf,
    path: String,
    open: bool,
}

impl Drop for Attempt {
    fn drop(&mut self) {
        if !self.open {
            return;
        }
        let cancel = std::process::Command::new(&self.program)
            .no_console()
            .args(["api", "DELETE", &self.path])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Ok(mut child) = cancel {
            // Reaped off to the side so a drop never waits for it.
            std::thread::spawn(move || child.wait());
        }
    }
}

fn wait<'a>(program: &'a Path, path: &'a str) -> Pending<()> {
    let (program, path) = (program.to_owned(), path.to_owned());
    Box::pin(async move {
        loop {
            let status = api(&program, "GET", &path, None).await?;
            let status = &status["data"];
            match status["status"].as_str() {
                Some("complete") => return Ok(()),
                Some("pending") => {}
                Some("failed") => bail!(
                    "{}",
                    status["message"].as_str().unwrap_or("The sign-in failed.")
                ),
                _ => bail!("The sign-in expired."),
            }
            async_io::Timer::after(POLL).await;
        }
    })
}

/// One request to the running server. A refusal carries the server's own
/// words, which it prints as JSON.
async fn api(
    program: &Path,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> anyhow::Result<Value> {
    let mut command = Command::new(program);
    command.no_console();
    command.arg("api").arg(method).arg(path);
    if let Some(body) = body {
        command.args(["-H", "content-type:application/json", "-d", body]);
    }
    for var in vortex_agent::PARENT_SESSION_VARS {
        command.env_remove(var);
    }
    let output = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .with_context(|| format!("cannot start {}", program.display()))?;
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    if output.status.success() {
        return Ok(reply);
    }
    match reply["message"].as_str() {
        Some(message) => bail!("{message}"),
        None => bail!("OpenCode refused the request"),
    }
}
