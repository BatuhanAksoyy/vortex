//! Agents reading and changing Vortex's settings: what the settings page
//! shows, for the project of the chat that asks.

use std::{fmt::Write as _, path::Path};

use gpui_kit::{App, Context, Window, component::ThemeMode};
use serde_json::Value;
use vortex_bridge::{Reply, SettingsCall, SettingsScope};
use vortex_settings::{CATALOG, Entry, Kind, Layers, Scope, UNLISTED};

use super::{Workspace, key_tools};

impl Workspace {
    pub(super) fn settings_call(
        &mut self,
        call: SettingsCall,
        project: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let call = match about_keys(call, cx) {
            Ok(reply) => {
                self.reload_config(window, cx);
                return reply;
            }
            Err(call) => call,
        };
        let layers = match Layers::read(Some(project), Value::Null) {
            Ok(layers) => layers,
            Err(error) => return Reply::failed(format!("Cannot read the settings: {error:#}")),
        };
        match call {
            SettingsCall::Get { key: Some(key) } => describe_one(&layers, &key),
            SettingsCall::Help => key_tools::help(cx),
            SettingsCall::Get { key: None } => Reply::text(format!(
                "{}\n\nKeyboard shortcuts:\n{}",
                describe_all(&layers, cx),
                key_tools::describe_all(cx)
            )),
            SettingsCall::Set { key, value, scope } => {
                let checked = value
                    .as_ref()
                    .map_or(Ok(()), |value| crate::config::check(&key, value, cx));
                let reply = match checked {
                    Ok(()) => set(layers, &key, value, scope),
                    Err(error) => Reply::failed(format!("Not set: {error:#}.")),
                };
                if !reply.error {
                    self.reload_config(window, cx);
                }
                reply
            }
        }
    }
}

/// The answer to a call about a keyboard shortcut; any other call back.
fn about_keys(call: SettingsCall, cx: &App) -> Result<Reply, SettingsCall> {
    match &call {
        SettingsCall::Get { key: Some(key) } => {
            let command = key_tools::command_of(key).map(str::to_owned);
            command
                .map(|it| key_tools::describe_one(&it, cx))
                .ok_or(call)
        }
        SettingsCall::Set { key, value, .. } => {
            let reply = key_tools::command_of(key).map(|it| key_tools::set(it, value.as_ref(), cx));
            reply.ok_or(call)
        }
        SettingsCall::Get { key: None } | SettingsCall::Help => Err(call),
    }
}

fn set(mut layers: Layers, key: &str, value: Option<Value>, scope: SettingsScope) -> Reply {
    let (scope, place) = match scope {
        SettingsScope::User => (Scope::Global, "every project"),
        SettingsScope::Project => (Scope::Project, "this project"),
    };
    let path: Vec<&str> = key.split('.').collect();
    if let Err(error) = layers.set(scope, &path, value.clone()) {
        return Reply::failed(format!("Cannot change `{key}`: {error:#}"));
    }
    if let Some(value) = value {
        return Reply::text(format!("Set `{key}` to {value} for {place}."));
    }
    let (now, _) = layers.value(Scope::Project, &path);
    let now = now.map_or_else(|| "nothing".to_owned(), Value::to_string);
    Reply::text(format!(
        "Took `{key}` out of the settings for {place}; it is {now} now."
    ))
}

fn describe_one(layers: &Layers, key: &str) -> Reply {
    let path: Vec<&str> = key.split('.').collect();
    match layers.value(Scope::Project, &path) {
        (Some(value), from) => Reply::text(format!("`{key}` is {value}, {}.", source(from))),
        (None, _) => Reply::failed(format!("There is no setting `{key}`.")),
    }
}

fn describe_all(layers: &Layers, cx: &App) -> String {
    let mut told = String::from("Vortex's settings, as the settings page shows them.\n");
    for entry in CATALOG {
        let (value, from) = layers.value(Scope::Project, &entry.path());
        let value = value.map_or_else(String::new, Value::to_string);
        let _ = write!(
            told,
            "\n- `{}` = {value} ({}): {}",
            entry.key,
            source(from),
            entry.title
        );
        if !entry.description.is_empty() {
            let _ = write!(told, ". {}", entry.description);
        }
        let _ = write!(told, " Takes {}.", takes(entry, cx));
    }
    told.push_str("\n\nOthers, which the page does not show and can be set the same way:\n");
    for (key, about) in UNLISTED {
        let path: Vec<&str> = key.split('.').collect();
        let (value, from) = layers.value(Scope::Project, &path);
        let value = value.map_or_else(String::new, Value::to_string);
        let _ = write!(told, "\n- `{key}` = {value} ({}): {about}.", source(from));
    }
    told
}

fn source(from: Option<Scope>) -> &'static str {
    match from {
        None => "the default",
        Some(Scope::Global) => "set for every project",
        Some(Scope::Project) => "set for this project",
        Some(Scope::Chat) => "set for the session",
    }
}

fn takes(entry: &Entry, cx: &App) -> String {
    let themes = |mode| {
        let names = crate::appearance::theme_names(mode, cx);
        format!("one of \"{}\"", names.join("\", \""))
    };
    match entry.kind {
        Kind::Toggle => "true or false".to_owned(),
        Kind::Number { min, max, .. } => format!("a number from {min} to {max}"),
        Kind::Text => "text".to_owned(),
        Kind::Theme if entry.key == "theme.light" => themes(ThemeMode::Light),
        Kind::Theme => themes(ThemeMode::Dark),
        Kind::Choice(options) => {
            let values: Vec<String> = options.iter().map(|(it, _)| format!("\"{it}\"")).collect();
            format!("one of {}", values.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Only the project's scope, so the user's own file is never written.
    #[gpui_kit::test]
    fn an_agent_changes_a_projects_setting_and_reads_it_back(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        let project = tempfile::tempdir().unwrap();
        let read = || Layers::read(Some(project.path()), Value::Null).unwrap();
        let reply = set(
            read(),
            "editor.font_size",
            Some(json!(17)),
            SettingsScope::Project,
        );
        assert_eq!(
            reply,
            Reply::text("Set `editor.font_size` to 17 for this project.")
        );
        let read_back = describe_one(&read(), "editor.font_size");
        assert_eq!(
            read_back,
            Reply::text("`editor.font_size` is 17, set for this project.")
        );
        let all = cx.update(|cx| describe_all(&read(), cx));
        assert!(all.contains("- `editor.font_size` = 17 (set for this project)"));
        assert!(
            all.contains("- `git.commit.subject_max` = 72 (the default)"),
            "{all}"
        );
        let reset = set(read(), "editor.font_size", None, SettingsScope::Project);
        assert!(!reset.error, "{reset:?}");
        assert!(describe_one(&read(), "editor.nope").error);
    }
}
