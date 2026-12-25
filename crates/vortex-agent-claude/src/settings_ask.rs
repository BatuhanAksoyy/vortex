//! Claude Code's own settings: what the CLI's `get_settings` says is in
//! effect for a folder, and in which file each value is set. The CLI
//! describes no settings it has but those, so the ones set are the ones
//! shown, each typed by its value.
//!
//! The CLI changes only a few settings itself (`update_settings`), so a
//! change is written to the user's settings.json, which the CLI keeps as
//! plain JSON and reads again while it runs.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde_json::Value;
use vortex_agent::{FieldKind, HarnessField, HarnessSettings, Lifespan, scalars, set_at, value_at};

use crate::{outgoing, usage_ask::Asked};

/// No tools, MCP servers or hooks: nothing the user configured runs for a
/// question about settings, which come from the files as a session's do.
const ARGS: &[&str] = &[
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--tools",
    "",
    "--strict-mcp-config",
    "--no-session-persistence",
    "--settings",
    NO_HOOKS,
];
/// Without it, reading the settings would run the user's `SessionStart`
/// hooks. It shows as a command-line setting, which is Vortex's, not the
/// user's.
const NO_HOOKS: &str = r#"{"disableAllHooks":true}"#;
const HOOKS_KEY: &str = "disableAllHooks";
const SETTINGS_ID: &str = "vortex-harness-settings";
/// The settings file Vortex writes, as the CLI names it.
const USER_SOURCE: &str = "userSettings";

pub async fn read(program: PathBuf, cwd: PathBuf) -> anyhow::Result<HarnessSettings> {
    let asked = Asked {
        program,
        env: Vec::new(),
        cwd,
        args: ARGS,
    };
    let reply = asked
        .control(&outgoing::get_settings(SETTINGS_ID), SETTINGS_ID)
        .await?;
    Ok(settings(&reply))
}

/// The settings a `get_settings` reply holds.
#[must_use]
pub fn settings(reply: &Value) -> HarnessSettings {
    let mut sources: Vec<Value> = reply["sources"].as_array().cloned().unwrap_or_default();
    for source in &mut sources {
        if source["source"] == "flagSettings"
            && let Some(flags) = source["settings"].as_object_mut()
        {
            flags.remove(HOOKS_KEY);
        }
    }
    let fields = scalars(&reply["effective"])
        .into_iter()
        .filter_map(|(key, value)| {
            let value = if key == HOOKS_KEY {
                // As the user's own files set it, if they do.
                let mut set = sources.iter().rev();
                set.find_map(|source| value_at(&source["settings"], &key))?
                    .clone()
            } else {
                value
            };
            let kind = FieldKind::of(&value)?;
            Some(HarnessField {
                set_elsewhere: elsewhere(&sources, &key),
                key,
                about: None,
                kind,
                value,
            })
        })
        .collect();
    HarnessSettings { fields }
}

/// The setting that says how long the CLI keeps a conversation, and what it
/// goes by without it.
const LIFESPAN_KEY: &str = "cleanupPeriodDays";
const USUAL_LIFESPAN: u64 = 30;

/// How long the CLI keeps a conversation, by its `settings`.
#[must_use]
pub fn lifespan(settings: &HarnessSettings) -> Option<Lifespan> {
    let mut fields = settings.fields.iter();
    let set = fields.find(|field| field.key == LIFESPAN_KEY);
    let days = set.map_or(Some(USUAL_LIFESPAN), |set| set.value.as_u64())?;
    Some(Lifespan {
        days,
        setting: set
            .is_none_or(HarnessField::editable)
            .then(|| LIFESPAN_KEY.to_owned()),
    })
}

/// The file a value comes from when not the user's settings.json: the
/// last source setting it, as later sources win.
fn elsewhere(sources: &[Value], key: &str) -> Option<String> {
    let source = sources
        .iter()
        .rev()
        .find(|source| value_at(&source["settings"], key).is_some())?;
    let name = source["source"].as_str().unwrap_or_default();
    (name != USER_SOURCE).then(|| source_label(name).to_owned())
}

fn source_label(source: &str) -> &str {
    match source {
        "projectSettings" => ".claude/settings.json",
        "localSettings" => ".claude/settings.local.json",
        "policySettings" => "managed settings",
        "flagSettings" => "command-line settings",
        other => other,
    }
}

/// Sets dotted `key` in the user's settings.json, or with `None` takes it
/// out. A file that is not JSON is left alone.
pub fn write(key: &str, value: Option<Value>) -> anyhow::Result<()> {
    let dir = crate::history::config_dir().context("no home folder for Claude's settings")?;
    write_in(&dir.join("settings.json"), key, value)
}

/// Writes in place, so a settings.json kept as a link elsewhere stays one.
pub fn write_in(file: &Path, key: &str, value: Option<Value>) -> anyhow::Result<()> {
    let mut settings = match std::fs::read_to_string(file) {
        Ok(text) => serde_json::from_str(&text)
            .with_context(|| format!("{} is not JSON; edit it by hand", file.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Value::Null,
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", file.display())),
    };
    set_at(&mut settings, key, value);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(&settings)? + "\n";
    std::fs::write(file, text).with_context(|| format!("cannot write {}", file.display()))
}
