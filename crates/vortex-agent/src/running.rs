//! Running what checks, installs and updates the agents' CLIs, and saying
//! in plain words why it failed.

use std::{
    error::Error,
    fmt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context as _, bail};
use vortex_sys::NoConsole as _;

use crate::PARENT_SESSION_VARS;

/// The CLIs give up on their own checks after five seconds.
const CHECK_SECONDS: &str = "10";
/// Lines of a failed command's output kept to say why.
const ERROR_LINES: usize = 6;

/// How curl, npm and PowerShell say that they reached no server.
const NO_CONNECTION: [&str; 14] = [
    "curl: (5)",
    "curl: (6)",
    "curl: (7)",
    "curl: (28)",
    "curl: (35)",
    "Could not resolve host",
    "Failed to connect",
    "ENOTFOUND",
    "EAI_AGAIN",
    "ECONNREFUSED",
    "ETIMEDOUT",
    "remote name could not be resolved",
    "No such host is known",
    "Unable to connect to the remote server",
];

/// A server was not reached, as without a connection.
#[derive(Debug)]
pub struct Unreached {
    host: Option<String>,
    said: String,
}

impl Unreached {
    /// What the program that tried said of it.
    #[must_use]
    pub fn said(&self) -> &str {
        &self.said
    }

    /// `said`, when it tells of a server not reached, as such an error;
    /// `address` is where the server's name is looked for.
    fn told_by(said: &str, address: &str) -> Option<Self> {
        let unreached = NO_CONNECTION.iter().any(|told| said.contains(told));
        unreached.then(|| Self {
            host: host(address),
            said: said.to_owned(),
        })
    }
}

impl fmt::Display for Unreached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let host = self.host.as_deref().unwrap_or("the download server");
        write!(f, "Could not reach {host}. Check your connection.")
    }
}

impl Error for Unreached {}

/// The server the first address in `text` names.
fn host(text: &str) -> Option<String> {
    let (_, rest) = text.split_once("https://")?;
    let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-');
    Some(rest[..end.unwrap_or(rest.len())].to_owned())
}

/// Read with `curl`, which every supported system has, so Vortex carries no
/// HTTP client for one request an hour.
///
/// # Errors
/// When curl cannot run or the request fails: [`Unreached`] where there was
/// no connection.
pub fn fetch(url: &str) -> anyhow::Result<String> {
    let output = Command::new("curl")
        .no_console()
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--max-time", CHECK_SECONDS, url])
        .stdin(Stdio::null())
        .output()
        .context("cannot run curl")?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let said = format!("cannot read {url}: {}", said.trim());
        return Err(match Unreached::told_by(&said, url) {
            Some(unreached) => unreached.into(),
            None => anyhow::Error::msg(said),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs the install script at `url` as its own page says to, `curl | bash`,
/// but fails when the download does: a pipe otherwise ends as well as its
/// last command, which ran nothing.
#[must_use]
pub fn piped_script(url: &str) -> (PathBuf, Vec<String>) {
    let script = format!("curl -fsSL {url} | bash");
    let args = ["-o", "pipefail", "-c", &script].map(str::to_owned);
    ("bash".into(), args.to_vec())
}

/// A command as a user would type it: `sh -c` and PowerShell's `-Command`
/// show the script they run.
pub(crate) fn shown(program: &Path, args: &[String]) -> String {
    if let [.., flag, script] = args
        && (flag == "-c" || flag == "-Command")
    {
        return script.clone();
    }
    let name = program.file_name().unwrap_or(program.as_os_str());
    let words = std::iter::once(name.to_string_lossy().into_owned()).chain(args.iter().cloned());
    words.collect::<Vec<_>>().join(" ")
}

/// Runs `program` and waits for it; `what` names it in the errors, which
/// end with its last lines.
pub(crate) fn run(program: &Path, args: &[String], what: &str) -> anyhow::Result<()> {
    // A bare name such as `npm` is `npm.cmd` on Windows, which only a
    // search with its extension finds.
    let program = vortex_sys::find_program(program).unwrap_or_else(|| program.to_owned());
    let output = command(&program)
        .args(args)
        .output()
        .with_context(|| format!("cannot start the {what}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = [output.stdout, output.stderr].concat();
    let said = last_lines(&String::from_utf8_lossy(&said));
    if let Some(unreached) = Unreached::told_by(&said, &args.join(" ")) {
        return Err(unreached.into());
    }
    bail!("the {what} failed: {said}")
}

/// Without the parent session's variables, which would make it a nested
/// session of whatever terminal started Vortex.
pub(crate) fn command(path: &Path) -> Command {
    let mut command = Command::new(path);
    command.no_console();
    command.stdin(Stdio::null());
    for var in PARENT_SESSION_VARS {
        command.env_remove(var);
    }
    command
}

fn last_lines(said: &str) -> String {
    let lines: Vec<&str> = said
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(ERROR_LINES)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_keeps_its_last_lines() {
        let said: Vec<String> = (1..=10).map(|n| format!("line {n}")).collect();
        let said = said.join("\n");
        assert_eq!(last_lines(&said).lines().next(), Some("line 5"));
    }

    #[test]
    fn no_connection_is_told_in_plain_words() {
        let url = "https://downloads.claude.ai/claude-code-releases/latest";
        let said = format!("cannot read {url}: curl: (6) Could not resolve host");
        let error = Unreached::told_by(&said, url).unwrap();
        assert_eq!(
            error.to_string(),
            "Could not reach downloads.claude.ai. Check your connection."
        );
        assert_eq!(error.said(), said);
        let npm = "npm error code ENOTFOUND";
        let error = Unreached::told_by(npm, "install --global @openai/codex@latest").unwrap();
        assert!(error.to_string().contains("the download server"));
        assert!(Unreached::told_by("curl: (22) 404", url).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_script_that_cannot_be_downloaded_fails() {
        // No server listens there.
        let (program, args) = piped_script("https://127.0.0.1:9/install.sh");
        let error = run(&program, &args, "installation").unwrap_err();
        assert!(error.is::<Unreached>(), "{error:#}");
        assert_eq!(
            shown(&program, &args),
            "curl -fsSL https://127.0.0.1:9/install.sh | bash"
        );
    }
}
