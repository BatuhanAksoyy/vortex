use std::path::{Path, PathBuf};

use anyhow::Context as _;
use vortex_agent::{Cli, Method, Program, fetch, parse_version};

use crate::Agent;

const PACKAGE: &str = "@opencode/cli";
const FORMULA: &str = "anomalyco/tap/opencode-v2";
const REGISTRY: &str = "https://registry.npmjs.org";
const ANTIGRAVITY_RELEASES: &str =
    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests";
const ANTIGRAVITY_INSTALLER: &str = "https://antigravity.google/cli/install.sh";

pub struct AcpCli {
    agent: Agent,
    program: Program,
}

impl AcpCli {
    #[must_use]
    pub fn new(agent: Agent, program: impl Into<Program>) -> Self {
        Self {
            agent,
            program: program.into(),
        }
    }
}

impl Cli for AcpCli {
    fn title(&self) -> &'static str {
        self.agent.title()
    }

    fn program(&self) -> PathBuf {
        self.program.path()
    }

    fn is_native(&self, _: &[&str]) -> bool {
        self.agent == Agent::Antigravity
    }

    fn latest(&self, _: &Method) -> anyhow::Result<String> {
        match self.agent {
            Agent::OpenCode => {
                let body = fetch(&format!("{REGISTRY}/{PACKAGE}/latest"))?;
                published_version(&body).context("the npm registry has no version")
            }
            Agent::Antigravity => {
                let platform =
                    antigravity_platform().context("no Antigravity build for this system")?;
                let body = fetch(&format!("{ANTIGRAVITY_RELEASES}/{platform}.json"))?;
                published_version(&body).context("the release manifest has no version")
            }
        }
    }

    /// Antigravity updates itself while it runs.
    fn updater(&self, method: &Method) -> Option<(PathBuf, Vec<String>)> {
        let args = ["install", "--global", &format!("{PACKAGE}@latest")].map(str::to_owned);
        (self.agent == Agent::OpenCode && *method == Method::Npm)
            .then(|| ("npm".into(), args.to_vec()))
    }

    fn cask(&self) -> Option<&'static str> {
        (self.agent == Agent::Antigravity).then_some("antigravity-cli")
    }

    fn installer(&self) -> Option<(PathBuf, Vec<String>)> {
        if self.agent == Agent::Antigravity {
            let script = format!("curl -fsSL {ANTIGRAVITY_INSTALLER} | bash");
            return Some(("bash".into(), vec!["-c".to_owned(), script]));
        }
        let brew = Program::new("brew", &[]).path();
        if brew.is_absolute() {
            return Some((brew, ["install", FORMULA].map(str::to_owned).to_vec()));
        }
        let npm = vortex_agent::on_path(Path::new("npm"));
        npm.then(|| self.updater(&Method::Npm)).flatten()
    }
}

/// The name its release manifests give this system, for the systems it
/// has a build for.
fn antigravity_platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("darwin_arm64"),
        ("macos", "x86_64") => Some("darwin_amd64"),
        ("linux", "aarch64") => Some("linux_arm64"),
        ("linux", "x86_64") => Some("linux_amd64"),
        _ => None,
    }
}

fn published_version(body: &str) -> Option<String> {
    let package: serde_json::Value = serde_json::from_str(body).ok()?;
    parse_version(package.get("version")?.as_str()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registry_entry_and_a_release_manifest_name_the_newest_version() {
        assert_eq!(
            published_version(r#"{"name":"@opencode/cli","version":"1.2.3"}"#).as_deref(),
            Some("1.2.3")
        );
        assert_eq!(
            published_version(r#"{"version":"1.6.0","url":"https://example.com/a.tar.gz"}"#)
                .as_deref(),
            Some("1.6.0")
        );
        assert_eq!(published_version("{}"), None);
    }

    #[test]
    fn only_opencode_is_updated_by_vortex() {
        let opencode = AcpCli::new(Agent::OpenCode, Program::new("opencode", &[]));
        let antigravity = AcpCli::new(Agent::Antigravity, Program::new("agy", &[]));
        assert!(opencode.updater(&Method::Npm).is_some());
        assert!(antigravity.updater(&Method::Npm).is_none());
        assert_eq!(antigravity.cask(), Some("antigravity-cli"));
    }
}
