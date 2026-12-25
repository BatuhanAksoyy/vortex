//! The settings a person or an agent changes one at a time: each one's key,
//! what it is called and does, and the values it takes. The settings page
//! is drawn from it, and the agents' settings tools describe and check
//! against it. Lists and rules stay in the settings file and the commit
//! settings page.

use serde_json::Value;

use crate::{edit::get, load::DEFAULT_SETTINGS, load::parse_jsonc, merge::merge, model::Settings};

mod list;
mod section;

pub use list::CATALOG;
pub use section::Section;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Toggle,
    Number {
        min: f64,
        max: f64,
        step: f64,
    },
    Text,
    /// One of these values, each with its label.
    Choice(&'static [(&'static str, &'static str)]),
    /// The name of a theme Vortex knows.
    Theme,
}

const SUBAGENT_MODELS: &[(&str, &str)] = &[
    ("", "As Claude picks"),
    ("haiku", "Haiku"),
    ("sonnet", "Sonnet"),
    ("opus", "Opus"),
    ("fable", "Fable"),
];

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// Dotted, such as `editor.font_size`.
    pub key: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub kind: Kind,
    pub section: Section,
}

impl Entry {
    /// The path to the value, as [`crate::get`] and [`crate::Layers`] take it.
    #[must_use]
    pub fn path(&self) -> Vec<&'static str> {
        self.key.split('.').collect()
    }
}

/// The entry for dotted `key`.
#[must_use]
pub fn find(key: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|entry| entry.key == key)
}

/// Why `value` cannot be the setting at dotted `key`, checked against
/// the whole settings so the type and the range both hold.
///
/// # Errors
/// When there is no such setting, or the value does not fit it.
pub fn check(key: &str, value: &Value) -> anyhow::Result<()> {
    let mut merged = parse_jsonc(DEFAULT_SETTINGS)?;
    let path: Vec<&str> = key.split('.').collect();
    if path.iter().any(|name| name.is_empty()) || get(&merged, &path).is_none() {
        anyhow::bail!("there is no setting `{key}`");
    }
    let mut layer = Value::Null;
    crate::set_in_value(&mut layer, &path, Some(value.clone()));
    merge(&mut merged, layer);
    let settings: Settings = serde_json::from_value(merged)
        .map_err(|error| anyhow::anyhow!("`{key}` cannot be {value}: {error}"))?;
    let errors = settings.range_errors();
    if !errors.is_empty() {
        anyhow::bail!(errors.join("; "));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
