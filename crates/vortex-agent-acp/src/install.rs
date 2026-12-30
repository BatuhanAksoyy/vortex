use std::path::{Path, PathBuf};

use anyhow::Context as _;
use async_process::Command;
use vortex_agent::{Cli, Method, Program, fetch, parse_version, piped_script};

use vortex_sys::NoConsole as _;

use crate::Agent;

const PACKAGE: &str = "@opencode/cli";
/// `OpenCode` 1's package, which installs the same command.
const OLD_PACKAGE: &str = "opencode-ai";
/// The first `OpenCode` that Vortex can work with: earlier ones refuse the
/// configuration it hands them.
const OPENCODE_SINCE: &str = "2";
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
        if self.agent != Agent::OpenCode || *method != Method::Npm {
            return None;
        }
        // npm leaves a command another package installed alone otherwise.
        let over = vortex_sys::find_program(&self.program.path())
            .and_then(|found| vortex_sys::canonical(&found).ok())
            .is_some_and(|path| is_old_package(&path))
            .then_some("--force");
        let package = format!("{PACKAGE}@latest");
        let args = ["install", "--global"].into_iter().chain(over);
        let args = args.chain([package.as_str()]).map(str::to_owned);
        Some(("npm".into(), args.collect()))
    }

    fn cask(&self) -> Option<&'static str> {
        (self.agent == Agent::Antigravity).then_some("antigravity-cli")
    }

    fn installer(&self) -> Option<(PathBuf, Vec<String>)> {
        if self.agent == Agent::Antigravity {
            return Some(piped_script(ANTIGRAVITY_INSTALLER));
        }
        let brew = Program::new("brew", &[]).path();
        if brew.is_absolute() {
            return Some((brew, ["install", FORMULA].map(str::to_owned).to_vec()));
        }
        let npm = vortex_agent::on_path(Path::new("npm"));
        npm.then(|| self.updater(&Method::Npm)).flatten()
    }
}

/// Whether the program at `path`, its links resolved, is of `OpenCode` 1's
/// npm package. On Windows a script beside `node_modules` runs it.
fn is_old_package(path: &Path) -> bool {
    let beside = path.parent().map(|folder| folder.join("node_modules"));
    path.iter().any(|part| part == OLD_PACKAGE)
        || beside.is_some_and(|packages| {
            packages.join(OLD_PACKAGE).is_dir() && !packages.join(PACKAGE).is_dir()
        })
}

/// Why Vortex cannot work with `agent` at `version`, if it is too old.
pub fn too_old(agent: Agent, version: &str) -> Option<String> {
    let old = agent == Agent::OpenCode && vortex_agent::is_newer(OPENCODE_SINCE, version);
    old.then(|| {
        format!(
            "Vortex works with OpenCode 2, and OpenCode {version} is installed here. Install \
             OpenCode 2, then send your message again."
        )
    })
}

/// [`too_old`] for what the program says its version is, for one that ends
/// before it tells.
pub async fn is_too_old(agent: Agent, program: &Path) -> Option<String> {
    let mut command = Command::new(program);
    command.no_console();
    let said = command.arg("--version").output().await.ok()?;
    let version = parse_version(&String::from_utf8_lossy(&said.stdout))?;
    too_old(agent, &version)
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
    fn opencode_1_is_told_and_its_command_replaced() {
        assert!(too_old(Agent::OpenCode, "1.19.6").is_some_and(|why| why.contains("1.19.6")));
        assert_eq!(too_old(Agent::OpenCode, "2.0.0"), None);
        assert_eq!(too_old(Agent::OpenCode, "2.7.0"), None);
        assert_eq!(too_old(Agent::Antigravity, "1.0.4"), None);

        let dir = tempfile::tempdir().unwrap();
        let folder = |name: &str| std::fs::create_dir_all(dir.path().join(name)).unwrap();
        let args = |package: &str| {
            let bin = dir.path().join(format!("{package}/bin"));
            std::fs::create_dir_all(&bin).unwrap();
            let program = Program::new("opencode", &[]);
            std::fs::write(bin.join("opencode"), "").unwrap();
            program.choose(Some(bin.join("opencode")));
            let cli = AcpCli::new(Agent::OpenCode, program);
            cli.updater(&Method::Npm).unwrap().1.join(" ")
        };
        let plain = "install --global @opencode/cli@latest";
        assert_eq!(args("lib/node_modules/@opencode/cli"), plain);
        let over = "install --global --force @opencode/cli@latest";
        assert_eq!(args("lib/node_modules/opencode-ai"), over);

        folder("npm/node_modules/opencode-ai");
        let script = dir.path().join("npm/opencode.cmd");
        assert!(is_old_package(&script));
        folder("npm/node_modules/@opencode/cli");
        assert!(!is_old_package(&script), "it runs the new one by now");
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
