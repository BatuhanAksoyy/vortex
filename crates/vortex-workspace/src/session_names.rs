//! The names the user gave conversations. The harnesses name a conversation
//! by what was said in it (Claude after the last prompt, until it writes a
//! title of its own), and a name given here wins over that. Vortex keeps
//! them itself, so they hold for every harness and no stored conversation
//! is edited.

use std::{collections::HashMap, path::Path};

use vortex_agent::PastSession;

use crate::kept_file::KeptFile;

const FILE: &str = "session-names.json";

#[derive(Default)]
pub struct SessionNames {
    file: KeptFile,
    names: HashMap<String, String>,
}

impl SessionNames {
    /// The names kept in `dir`; none are kept without one.
    pub fn in_dir(dir: Option<&Path>) -> Self {
        let file = KeptFile::in_dir(dir, FILE);
        let names = file.read();
        Self { file, names }
    }

    /// Names conversation `id` `name`.
    pub fn set(&mut self, id: &str, name: &str) -> anyhow::Result<()> {
        self.names.insert(id.to_owned(), name.to_owned());
        self.file.change(|kept: &mut HashMap<String, String>| {
            kept.insert(id.to_owned(), name.to_owned());
        })
    }

    pub fn get(&self, id: &str) -> Option<&str> {
        self.names.get(id).map(String::as_str)
    }

    /// Titles the conversations in `sessions` that have a name.
    pub fn apply(&self, sessions: &mut [PastSession]) {
        for session in sessions {
            if let Some(name) = self.names.get(&session.id) {
                session.title.clone_from(name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use vortex_agent::PastSession;

    use super::SessionNames;

    fn session(id: &str, title: &str) -> PastSession {
        PastSession {
            id: id.to_owned(),
            title: title.to_owned(),
            updated_at: SystemTime::UNIX_EPOCH,
            open_elsewhere: false,
            agent: "claude",
        }
    }

    #[test]
    fn a_name_wins_over_the_title_and_outlives_the_window() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut names = SessionNames::in_dir(Some(dir.path()));
        names.set("a", "Release notes").expect("saved");
        let mut listed = [session("a", "fix the build"), session("b", "run tests")];
        SessionNames::in_dir(Some(dir.path())).apply(&mut listed);
        assert_eq!(listed[0].title, "Release notes");
        assert_eq!(
            listed[1].title, "run tests",
            "one not named keeps its title"
        );
    }

    #[test]
    fn two_windows_naming_different_conversations_keep_both_names() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut first = SessionNames::in_dir(Some(dir.path()));
        let mut second = SessionNames::in_dir(Some(dir.path()));
        first.set("a", "One").expect("saved");
        second.set("b", "Two").expect("saved");
        let mut listed = [session("a", ""), session("b", "")];
        SessionNames::in_dir(Some(dir.path())).apply(&mut listed);
        assert_eq!([&*listed[0].title, &*listed[1].title], ["One", "Two"]);
    }

    #[test]
    fn a_damaged_file_names_nothing() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join(super::FILE), "{ not json").expect("written");
        let mut listed = [session("a", "fix the build")];
        SessionNames::in_dir(Some(dir.path())).apply(&mut listed);
        assert_eq!(listed[0].title, "fix the build");
    }
}
