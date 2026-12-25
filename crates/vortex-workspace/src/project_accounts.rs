//! The account each project was last worked on with, by harness, so that a
//! personal account does not follow the user into a project for work. Kept
//! across restarts, on this computer alone.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use vortex_chat::SignIn;

/// By harness.
pub type LastSignIns = BTreeMap<String, SignIn>;

#[derive(Default)]
pub struct ProjectAccounts {
    projects: BTreeMap<PathBuf, LastSignIns>,
    /// Where they are kept; `None` keeps none.
    file: Option<PathBuf>,
}

impl ProjectAccounts {
    pub fn load(file: PathBuf) -> Self {
        Self {
            projects: read(&file).unwrap_or_default(),
            file: Some(file),
        }
    }

    /// The sign-ins last used in `folder`, in any window.
    pub fn of(&self, folder: &Path) -> LastSignIns {
        self.kept().remove(folder).unwrap_or_default()
    }

    /// Notes that `folder` was worked in on `agent` with `sign_in`.
    pub fn used(&mut self, folder: &Path, agent: &str, sign_in: SignIn) -> anyhow::Result<()> {
        self.projects = self.kept();
        let last = self.projects.entry(folder.to_owned()).or_default();
        if last.get(agent) == Some(&sign_in) {
            return Ok(());
        }
        last.insert(agent.to_owned(), sign_in);
        let Some(file) = &self.file else {
            return Ok(());
        };
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        std::fs::write(file, serde_json::to_string_pretty(&self.projects)?)
            .with_context(|| format!("cannot write {}", file.display()))
    }

    /// With what another window noted.
    fn kept(&self) -> BTreeMap<PathBuf, LastSignIns> {
        let kept = self.file.as_deref().and_then(read);
        kept.unwrap_or_else(|| self.projects.clone())
    }
}

fn read(file: &Path) -> Option<BTreeMap<PathBuf, LastSignIns>> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_project_keeps_its_own_account_for_each_harness() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data/project-accounts.json");
        let (shop, notes) = (Path::new("/work/shop"), Path::new("/home/notes"));
        let mut accounts = ProjectAccounts::load(file.clone());
        accounts
            .used(shop, "claude", SignIn::Added("work".into()))
            .unwrap();
        accounts.used(shop, "codex", SignIn::Usual).unwrap();
        // Another window's.
        let mut other = ProjectAccounts::load(file.clone());
        other
            .used(notes, "claude", SignIn::Added("own".into()))
            .unwrap();
        accounts.used(shop, "claude", SignIn::Usual).unwrap();

        let again = ProjectAccounts::load(file);
        let shop = again.of(shop);
        assert_eq!(shop.get("claude"), Some(&SignIn::Usual));
        assert_eq!(shop.get("codex"), Some(&SignIn::Usual));
        let own = SignIn::Added("own".into());
        assert_eq!(again.of(notes).get("claude"), Some(&own));
        assert_eq!(again.of(Path::new("/new")), LastSignIns::new());
    }
}
