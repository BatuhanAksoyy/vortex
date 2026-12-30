//! A harness's own settings, as it reports them, for Vortex to show and
//! change: which there are comes from the harness, not from Vortex.

use serde_json::{Map, Value};

use crate::StandingRule;

/// The settings a harness has, with the values it goes by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HarnessSettings {
    pub fields: Vec<HarnessField>,
    /// What the agent does unasked, by the rules the user gave it.
    pub allowed: Vec<StandingRule>,
}

/// One setting, by its dotted path in the harness's settings file.
#[derive(Clone, Debug, PartialEq)]
pub struct HarnessField {
    pub key: String,
    /// What the harness says the setting does.
    pub about: Option<String>,
    pub kind: FieldKind,
    /// The value in effect; `Null` while unset.
    pub value: Value,
    /// Whether a settings file sets it. Otherwise the value is the
    /// harness's own default.
    pub set: bool,
    /// Where a value set elsewhere than the user's own settings file comes
    /// from; Vortex changes only that file, so such a setting is not
    /// changed here.
    pub set_elsewhere: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Toggle,
    Number,
    Text,
    /// One of these values.
    Choice(Vec<String>),
}

impl FieldKind {
    /// The kind `value`'s type says, for a setting the harness describes
    /// no further; `None` for anything but a scalar.
    #[must_use]
    pub fn of(value: &Value) -> Option<Self> {
        match value {
            Value::Bool(_) => Some(Self::Toggle),
            Value::Number(_) => Some(Self::Number),
            Value::String(_) => Some(Self::Text),
            _ => None,
        }
    }
}

impl HarnessField {
    /// Whether Vortex may change it.
    #[must_use]
    pub fn editable(&self) -> bool {
        self.set_elsewhere.is_none()
    }
}

/// The scalar values of `settings`, by dotted path, objects opened one
/// level down: deeper ones are lists or tables only the file can edit.
#[must_use]
pub fn scalars(settings: &Value) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    let Some(top) = settings.as_object() else {
        return found;
    };
    for (key, value) in top {
        match value {
            Value::Object(inner) => found.extend(inner_scalars(key, inner)),
            value if FieldKind::of(value).is_some() => found.push((key.clone(), value.clone())),
            _ => {}
        }
    }
    found
}

fn inner_scalars<'a>(
    parent: &'a str,
    inner: &'a Map<String, Value>,
) -> impl Iterator<Item = (String, Value)> + 'a {
    inner
        .iter()
        .filter(|(_, value)| FieldKind::of(value).is_some())
        .map(move |(key, value)| (format!("{parent}.{key}"), value.clone()))
}

/// The value at dotted `key` in `settings`.
#[must_use]
pub fn value_at<'a>(settings: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(settings, |at, part| at.get(part))
}

/// Sets dotted `key` in `settings` to `value`, or with `None` takes it
/// out, along with an object it leaves empty.
pub fn set_at(settings: &mut Value, key: &str, value: Option<Value>) {
    if !settings.is_object() {
        *settings = Value::Object(Map::new());
    }
    let (parent, last) = key
        .rsplit_once('.')
        .map_or((None, key), |(p, l)| (Some(p), l));
    let Some(parent) = parent else {
        set_in(settings, last, value);
        return;
    };
    let Some(top) = settings.as_object_mut() else {
        return;
    };
    let inner = top
        .entry(parent.to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    set_in(inner, last, value);
    if inner.as_object().is_some_and(Map::is_empty) {
        top.remove(parent);
    }
}

fn set_in(object: &mut Value, key: &str, value: Option<Value>) {
    if !object.is_object() {
        *object = Value::Object(Map::new());
    }
    let Some(object) = object.as_object_mut() else {
        return;
    };
    match value {
        Some(value) => {
            object.insert(key.to_owned(), value);
        }
        None => {
            object.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{FieldKind, scalars, set_at, value_at};

    #[test]
    fn scalars_open_objects_one_level_down() {
        let settings = json!({
            "model": "opus",
            "includeCoAuthoredBy": false,
            "permissions": { "defaultMode": "plan", "allow": ["Bash"] },
            "env": { "A": "1", "deep": { "no": 1 } },
            "hooks": [],
            "unset": null,
        });
        let keys: Vec<String> = scalars(&settings).into_iter().map(|(key, _)| key).collect();
        assert_eq!(
            keys,
            [
                "model",
                "includeCoAuthoredBy",
                "permissions.defaultMode",
                "env.A"
            ]
        );
    }

    #[test]
    fn a_kind_follows_the_value() {
        assert_eq!(FieldKind::of(&json!(true)), Some(FieldKind::Toggle));
        assert_eq!(FieldKind::of(&json!(3)), Some(FieldKind::Number));
        assert_eq!(FieldKind::of(&json!("x")), Some(FieldKind::Text));
        assert_eq!(FieldKind::of(&json!([])), None);
    }

    #[test]
    fn a_dotted_key_is_set_and_taken_out() {
        let mut settings = json!({ "theme": "dark" });
        set_at(
            &mut settings,
            "permissions.defaultMode",
            Some(json!("plan")),
        );
        assert_eq!(
            value_at(&settings, "permissions.defaultMode"),
            Some(&json!("plan"))
        );
        set_at(&mut settings, "permissions.defaultMode", None);
        assert_eq!(
            settings,
            json!({ "theme": "dark" }),
            "the empty object goes too"
        );
        set_at(&mut settings, "theme", None);
        assert_eq!(settings, json!({}));
    }

    #[test]
    fn keys_keep_their_order() {
        let mut settings = json!({ "b": 1, "a": 2 });
        set_at(&mut settings, "c", Some(json!(3)));
        let keys: Vec<&String> = settings.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["b", "a", "c"]);
    }
}
