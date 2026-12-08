use std::path::{Path, PathBuf};

use anyhow::Context as _;
use vortex_agent::{Cli, Method, Program, fetch, parse_version};

const PACKAGE: &str = "@opencode/cli";
const FORMULA: &str = "anomalyco/tap/opencode-v2";
const REGISTRY: &str = "https://registry.npmjs.org";

pub struct OpenCodeCli {
    program: Program,
}

impl OpenCodeCli {
    #[must_use]
    pub fn new(program: impl Into<Program>) -> Self {
        Self {
            program: program.into(),
        }
    }
}

impl Cli for OpenCodeCli {
    fn title(&self) -> &'static str {
        "OpenCode"
    }

    fn program(&self) -> PathBuf {
        self.program.path()
    }

    fn is_native(&self, _: &[&str]) -> bool {
        false
    }

    fn latest(&self, _: &Method) -> anyhow::Result<String> {
        let body = fetch(&format!("{REGISTRY}/{PACKAGE}/latest"))?;
        published_version(&body).context("the npm registry has no version")
    }

    fn updater(&self, method: &Method) -> Option<(PathBuf, Vec<String>)> {
        let args = ["install", "--global", &format!("{PACKAGE}@latest")].map(str::to_owned);
        (*method == Method::Npm).then(|| ("npm".into(), args.to_vec()))
    }

    fn cask(&self) -> Option<&'static str> {
        None
    }

    fn installer(&self) -> Option<(PathBuf, Vec<String>)> {
        let brew = Program::new("brew", &[]).path();
        if brew.is_absolute() {
            return Some((brew, ["install", FORMULA].map(str::to_owned).to_vec()));
        }
        let npm = vortex_agent::on_path(Path::new("npm"));
        npm.then(|| self.updater(&Method::Npm)).flatten()
    }
}

fn published_version(body: &str) -> Option<String> {
    let package: serde_json::Value = serde_json::from_str(body).ok()?;
    parse_version(package.get("version")?.as_str()?)
}
