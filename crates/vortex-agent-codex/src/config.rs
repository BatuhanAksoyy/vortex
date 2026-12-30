//! Codex's own settings: what `config/read` says is in effect, typed by the
//! schema the installed CLI generates, so a new CLI's settings show without
//! a change to Vortex. A change is written with `config/value/write` to the
//! user's config.toml, which Codex edits keeping its comments.
//!
//! Both run with Vortex's own environment, not an added account's: an
//! account's home links to the shared config.toml, and Codex writing there
//! could put a file of its own in the link's place.

use std::path::{Path, PathBuf};
use vortex_sys::NoConsole as _;

use anyhow::Context as _;
use serde_json::{Map, Value, json};
use vortex_agent::{FieldKind, HarnessField, HarnessSettings, scalars, value_at};

use crate::client::Client;

/// The file in the generated schema's folder that holds every type.
const SCHEMA_FILE: &str = "codex_app_server_protocol.schemas.json";

pub async fn read(program: PathBuf, cwd: PathBuf) -> anyhow::Result<HarnessSettings> {
    let schema = schema(&program).await?;
    let mut client = Client::start(&program, Vec::new(), Some(&cwd)).await?;
    let read = client.request("config/read", read_params(&cwd)).await?;
    Ok(settings(&read, &schema))
}

pub async fn write(
    program: PathBuf,
    cwd: PathBuf,
    key: String,
    value: Option<Value>,
) -> anyhow::Result<()> {
    let mut client = Client::start(&program, Vec::new(), Some(&cwd)).await?;
    client
        .request("config/value/write", write_params(&key, value.as_ref()))
        .await?;
    Ok(())
}

#[must_use]
pub fn read_params(cwd: &Path) -> Value {
    json!({ "cwd": cwd.to_string_lossy(), "includeLayers": false })
}

/// `None` takes the key out of the file.
#[must_use]
pub fn write_params(key: &str, value: Option<&Value>) -> Value {
    json!({ "keyPath": key, "value": value, "mergeStrategy": "replace" })
}

/// The types of the installed CLI's protocol, by name.
async fn schema(program: &Path) -> anyhow::Result<Map<String, Value>> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let dir = std::env::temp_dir().join(format!("vortex-codex-schema-{nanos}"));
    let made = async_process::Command::new(program)
        .no_console()
        .args(["app-server", "generate-json-schema", "--out"])
        .arg(&dir)
        .output()
        .await;
    let text = std::fs::read_to_string(dir.join(SCHEMA_FILE));
    let _ = std::fs::remove_dir_all(&dir);
    made.with_context(|| format!("cannot start {}", program.display()))?;
    let bundle: Value = serde_json::from_str(&text.context("Codex wrote no schema")?)?;
    Ok(definitions(&bundle))
}

/// A schema's definitions, those of the `v2` protocol among them.
#[must_use]
pub fn definitions(bundle: &Value) -> Map<String, Value> {
    let mut all = bundle["definitions"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(Value::Object(v2)) = all.remove("v2") {
        all.extend(v2);
    }
    all
}

/// The settings `config/read` answered with, each typed as `schema` says
/// or, for one it does not describe, by its value.
#[must_use]
pub fn settings(read: &Value, schema: &Map<String, Value>) -> HarnessSettings {
    let config = &read["config"];
    let mut fields: Vec<HarnessField> = Vec::new();
    if let Some(properties) = schema
        .get("Config")
        .and_then(|c| c["properties"].as_object())
    {
        for (key, property) in properties {
            described(key, property, schema, &mut fields);
        }
    }
    for (key, value) in scalars(config) {
        if !fields.iter().any(|field| field.key == key)
            && let Some(kind) = FieldKind::of(&value)
        {
            fields.push(field(key, kind, None));
        }
    }
    for field in &mut fields {
        field.value = value_at(config, &field.key).cloned().unwrap_or(Value::Null);
        let origin = &read["origins"][&field.key];
        field.set = !origin.is_null();
        field.set_elsewhere = elsewhere(origin);
    }
    fields.sort_by(|a, b| a.key.cmp(&b.key));
    HarnessSettings {
        fields,
        allowed: Vec::new(),
    }
}

/// The fields `property` makes: itself, or the scalars of the object it is.
fn described(
    key: &str,
    property: &Value,
    schema: &Map<String, Value>,
    fields: &mut Vec<HarnessField>,
) {
    let about = description(property, schema);
    if let Some(kind) = kind(property, schema) {
        fields.push(field(key.to_owned(), kind, about));
        return;
    }
    let Some(inner) = object(property, schema).and_then(|it| it["properties"].as_object()) else {
        return;
    };
    for (name, inner) in inner {
        if let Some(kind) = kind(inner, schema) {
            let about = description(inner, schema);
            fields.push(field(format!("{key}.{name}"), kind, about));
        }
    }
}

fn field(key: String, kind: FieldKind, about: Option<String>) -> HarnessField {
    HarnessField {
        key,
        about,
        kind,
        value: Value::Null,
        set: false,
        set_elsewhere: None,
    }
}

/// Where a value comes from when not from the user's config.toml.
fn elsewhere(origin: &Value) -> Option<String> {
    let name = &origin["name"];
    match name["type"].as_str()? {
        "user" => None,
        layer => Some(name["file"].as_str().unwrap_or(layer).to_owned()),
    }
}

/// `property` with a reference followed.
fn resolved<'a>(property: &'a Value, schema: &'a Map<String, Value>) -> &'a Value {
    property["$ref"]
        .as_str()
        .and_then(|reference| reference.rsplit('/').next())
        .and_then(|name| schema.get(name))
        .unwrap_or(property)
}

/// How deep unions of unions are opened; the schema's types refer to one
/// another, so this also ends a type that refers to itself.
const UNION_DEPTH: usize = 3;

/// The variants of a union, unions in it opened too, but for `null`;
/// `property` itself otherwise.
fn variants<'a>(property: &'a Value, schema: &'a Map<String, Value>) -> Vec<&'a Value> {
    let mut found = Vec::new();
    open(property, schema, UNION_DEPTH, &mut found);
    found
}

fn open<'a>(
    property: &'a Value,
    schema: &'a Map<String, Value>,
    depth: usize,
    found: &mut Vec<&'a Value>,
) {
    let property = resolved(property, schema);
    let union = property["anyOf"]
        .as_array()
        .or_else(|| property["oneOf"].as_array());
    match union {
        Some(union) if depth > 0 => {
            for variant in union {
                open(variant, schema, depth - 1, found);
            }
        }
        _ if property["type"] == "null" => {}
        _ => found.push(property),
    }
}

/// The kind of a scalar setting; `None` for an object or a list. A union
/// of named values and objects offers its named values.
fn kind(property: &Value, schema: &Map<String, Value>) -> Option<FieldKind> {
    let variants = variants(property, schema);
    let mut choices = Vec::new();
    let mut kinds = Vec::new();
    for variant in &variants {
        if let Some(values) = variant["enum"].as_array() {
            choices.extend(values.iter().filter_map(Value::as_str).map(str::to_owned));
        } else if let Some(kind) = scalar(variant) {
            kinds.push(kind);
        }
    }
    match (kinds.first(), choices.is_empty()) {
        (Some(kind), _) => Some(kind.clone()),
        (None, false) => Some(FieldKind::Choice(choices)),
        (None, true) => None,
    }
}

fn scalar(variant: &Value) -> Option<FieldKind> {
    let types: Vec<&str> = match &variant["type"] {
        Value::String(one) => vec![one.as_str()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    types.into_iter().find_map(|kind| match kind {
        "boolean" => Some(FieldKind::Toggle),
        "integer" | "number" => Some(FieldKind::Number),
        "string" => Some(FieldKind::Text),
        _ => None,
    })
}

/// The object type `property` is, if it is one with fields of its own.
fn object<'a>(property: &'a Value, schema: &'a Map<String, Value>) -> Option<&'a Value> {
    variants(property, schema)
        .into_iter()
        .find(|variant| variant["properties"].is_object())
}

fn description(property: &Value, schema: &Map<String, Value>) -> Option<String> {
    let own = property["description"].as_str();
    let typed = || resolved(property, schema)["description"].as_str();
    let found = own.or_else(|| {
        variants(property, schema)
            .into_iter()
            .find_map(|variant| variant["description"].as_str())
            .or_else(typed)
    });
    found.map(str::to_owned)
}
