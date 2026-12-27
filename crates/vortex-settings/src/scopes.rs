//! The places a setting is chosen, lowest first: every project (the user's
//! file), one project (its `.vortex` files) and one chat. Each goes over the
//! ones below it, and the defaults lie under them all.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{
    edit::{get, set_in_file, set_in_value},
    load::{DEFAULT_SETTINGS, parse_jsonc, read_layer},
    merge::merge,
    paths::{project_settings_paths, user_settings_path},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    Global,
    Project,
    Chat,
}

/// What each scope sets, and the files the first two are kept in.
#[derive(Clone, Debug)]
pub struct Layers {
    defaults: Value,
    global: Value,
    project: Value,
    chat: Value,
    global_file: Option<PathBuf>,
    /// Where the project's shared settings are written.
    project_file: Option<PathBuf>,
    /// The project's personal file, which goes over the shared one.
    project_local: Option<PathBuf>,
    broken: Vec<BrokenFile>,
}

/// A settings file that cannot be read, so nothing in it is in use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenFile {
    pub path: PathBuf,
    /// Where the mistake is, counted from 1, when it is one of writing.
    pub line: Option<usize>,
    pub problem: String,
}

impl Layers {
    /// The layers of the project at `project`, if any, and of a chat whose
    /// own settings are `chat`. A file that cannot be read sets nothing and
    /// is one of [`broken`](Self::broken).
    ///
    /// # Errors
    /// When the settings Vortex comes with cannot be read.
    pub fn read(project: Option<&Path>, chat: Value) -> anyhow::Result<Self> {
        let (shared, local) = match project.map(project_settings_paths) {
            Some([shared, local]) => (Some(shared), Some(local)),
            None => (None, None),
        };
        let mut layers = Self {
            defaults: parse_jsonc(DEFAULT_SETTINGS)?,
            global: Value::Null,
            project: Value::Null,
            chat,
            global_file: user_settings_path(),
            project_file: shared,
            project_local: local,
            broken: Vec::new(),
        };
        layers.reread(Scope::Global);
        layers.reread(Scope::Project);
        Ok(layers)
    }

    /// The files that could not be read, whose settings are not in use.
    #[must_use]
    pub fn broken(&self) -> &[BrokenFile] {
        &self.broken
    }

    /// The file changes at `scope` are written to; a chat's have none.
    #[must_use]
    pub fn file(&self, scope: Scope) -> Option<&Path> {
        match scope {
            Scope::Global => self.global_file.as_deref(),
            Scope::Project => self.project_file.as_deref(),
            Scope::Chat => None,
        }
    }

    /// What `key` is with nothing set.
    #[must_use]
    pub fn default_of(&self, key: &[&str]) -> Option<&Value> {
        get(&self.defaults, key)
    }

    /// Whether there is a project to set settings for.
    #[must_use]
    pub fn has_project(&self) -> bool {
        self.project_file.is_some()
    }

    /// What the chat sets.
    #[must_use]
    pub fn chat(&self) -> &Value {
        &self.chat
    }

    /// The value work at `scope` goes by at `key`, and the scope that set
    /// it; `None` for a default.
    #[must_use]
    pub fn value(&self, scope: Scope, key: &[&str]) -> (Option<&Value>, Option<Scope>) {
        for below in [Scope::Chat, Scope::Project, Scope::Global] {
            if below > scope {
                continue;
            }
            if let Some(value) = get(self.layer(below), key) {
                return (Some(value), Some(below));
            }
        }
        (get(&self.defaults, key), None)
    }

    /// Sets `key` at `scope`, or takes it out there with `None`; a file is
    /// written at once.
    ///
    /// # Errors
    /// When the scope's file cannot be read or written, or there is none.
    pub fn set(&mut self, scope: Scope, key: &[&str], value: Option<Value>) -> anyhow::Result<()> {
        if scope == Scope::Chat {
            set_in_value(&mut self.chat, key, value);
            return Ok(());
        }
        let Some(file) = self.file(scope) else {
            anyhow::bail!("there is no settings file for {scope:?}");
        };
        set_in_file(file, key, value.as_ref())?;
        self.reread(scope);
        Ok(())
    }

    fn layer(&self, scope: Scope) -> &Value {
        match scope {
            Scope::Global => &self.global,
            Scope::Project => &self.project,
            Scope::Chat => &self.chat,
        }
    }

    fn reread(&mut self, scope: Scope) {
        match scope {
            Scope::Global => self.global = self.read_file(self.global_file.clone()),
            Scope::Project => {
                let mut project = self.read_file(self.project_file.clone());
                merge(&mut project, self.read_file(self.project_local.clone()));
                self.project = project;
            }
            Scope::Chat => {}
        }
    }

    fn read_file(&mut self, file: Option<PathBuf>) -> Value {
        let none = Value::Object(serde_json::Map::new());
        let Some(path) = file else {
            return none;
        };
        self.broken.retain(|broken| broken.path != path);
        let read = read_layer(&path).and_then(|layer| {
            crate::load::with_session(&self.defaults, &layer)?;
            Ok(layer)
        });
        read.unwrap_or_else(|error| {
            let mistake = error.downcast_ref::<serde_json_lenient::Error>();
            self.broken.push(BrokenFile {
                line: mistake.map(serde_json_lenient::Error::line),
                problem: format!("{error:#}"),
                path,
            });
            none
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Layers, Scope};

    const POLICY: [&str; 3] = ["git", "push", "policy"];

    fn at(layers: &Layers, scope: Scope) -> (Option<&serde_json::Value>, Option<Scope>) {
        layers.value(scope, &POLICY)
    }

    #[test]
    fn each_scope_goes_over_the_ones_below() {
        let dir = tempfile::tempdir().unwrap();
        let mut layers = Layers::read(Some(dir.path()), json!({})).unwrap();
        layers.global_file = Some(dir.path().join("user.json"));
        assert_eq!(
            layers.value(Scope::Chat, &POLICY),
            (Some(&json!("manual")), None)
        );

        layers
            .set(Scope::Global, &POLICY, Some(json!("never")))
            .unwrap();
        layers
            .set(Scope::Project, &POLICY, Some(json!("after_commit")))
            .unwrap();
        assert_eq!(
            at(&layers, Scope::Global),
            (Some(&json!("never")), Some(Scope::Global))
        );
        assert_eq!(
            at(&layers, Scope::Chat),
            (Some(&json!("after_commit")), Some(Scope::Project))
        );

        layers
            .set(Scope::Chat, &POLICY, Some(json!("session_end")))
            .unwrap();
        assert_eq!(at(&layers, Scope::Chat).1, Some(Scope::Chat));
        assert_eq!(
            at(&layers, Scope::Project).1,
            Some(Scope::Project),
            "only the session's"
        );

        layers.set(Scope::Project, &POLICY, None).unwrap();
        let shared = std::fs::read_to_string(dir.path().join(".vortex/settings.json")).unwrap();
        assert!(!shared.contains("after_commit"), "{shared}");
        assert_eq!(at(&layers, Scope::Project).1, Some(Scope::Global));
    }

    #[test]
    fn a_file_with_a_mistake_is_named_and_the_others_still_count() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(".vortex");
        std::fs::create_dir(&folder).unwrap();
        let shared = folder.join("settings.json");
        std::fs::write(&shared, "{\n  \"ui\": {}\n  \"git\": {}\n}").unwrap();
        let local = r#"{"git": {"push": {"policy": "never"}}}"#;
        std::fs::write(folder.join("local.json"), local).unwrap();
        let mut layers = Layers::read(Some(dir.path()), json!({})).unwrap();
        let broken = layers.broken().iter().find(|it| it.path == shared);
        assert_eq!(broken.unwrap().line, Some(3));
        assert_eq!(at(&layers, Scope::Project).0, Some(&json!("never")));
        let changed = layers.set(Scope::Project, &POLICY, Some(json!("manual")));
        assert!(changed.is_err(), "nothing is written over the mistake");

        std::fs::write(&shared, "{}").unwrap();
        layers
            .set(Scope::Project, &["ui", "font_size"], None)
            .unwrap();
        assert!(layers.broken().iter().all(|it| it.path != shared));
    }

    #[test]
    fn the_personal_project_file_goes_over_the_shared_one() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".vortex")).unwrap();
        let local = r#"{"git": {"commit": {"review": false}}}"#;
        std::fs::write(dir.path().join(".vortex/local.json"), local).unwrap();
        let layers = Layers::read(Some(dir.path()), json!({})).unwrap();
        let review = layers.value(Scope::Project, &["git", "commit", "review"]);
        assert_eq!(review, (Some(&json!(false)), Some(Scope::Project)));
    }
}
