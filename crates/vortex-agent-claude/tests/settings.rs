//! Replays reading Claude Code's settings as the settings page does, and
//! changes one in a settings file as Vortex writes it.

#[cfg(test)]
mod settings {
    use std::path::Path;

    use serde_json::{Value, json};
    use vortex_agent::{FieldKind, HarnessField, HookScope};
    use vortex_agent_claude::settings_ask::{forget_rule, lifespan, settings, write_in};

    /// The `get_settings` reply the capture recorded.
    fn reply() -> Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/settings.jsonl");
        let text = std::fs::read_to_string(path).unwrap();
        text.lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["msg"].clone())
            .find(|msg| msg["response"]["request_id"] == "vortex-harness-settings")
            .unwrap()["response"]["response"]
            .clone()
    }

    fn named<'a>(fields: &'a [HarnessField], key: &str) -> &'a HarnessField {
        fields.iter().find(|field| field.key == key).unwrap()
    }

    #[test]
    fn the_settings_in_effect_show_with_the_file_each_comes_from() {
        let fields = settings(&reply()).fields;
        let theme = named(&fields, "theme");
        assert_eq!(
            (&theme.kind, &theme.value),
            (&FieldKind::Text, &json!("dark"))
        );
        assert!(theme.editable(), "from the user's own settings");
        let co_author = named(&fields, "includeCoAuthoredBy");
        assert_eq!(co_author.kind, FieldKind::Toggle);
        assert_eq!(
            co_author.set_elsewhere.as_deref(),
            Some(".claude/settings.json")
        );
        let mode = named(&fields, "permissions.defaultMode");
        assert_eq!(mode.value, json!("plan"), "one level down");
        let style = named(&fields, "outputStyle");
        assert_eq!(
            style.set_elsewhere.as_deref(),
            Some(".claude/settings.local.json")
        );
        assert!(
            !fields
                .iter()
                .any(|field| field.key.starts_with("modelSettings")),
            "deeper objects only the file edits"
        );
    }

    #[test]
    fn conversations_are_kept_as_long_as_the_settings_say() {
        let mut reply = reply();
        let keeps = |reply: &Value| {
            let keeps = lifespan(&settings(reply)).unwrap();
            (keeps.days, keeps.setting.is_some())
        };
        assert_eq!(keeps(&reply), (30, true), "unset");
        reply["effective"]["cleanupPeriodDays"] = json!(90);
        for source in reply["sources"].as_array_mut().unwrap() {
            if source["source"] == "projectSettings" {
                source["settings"]["cleanupPeriodDays"] = json!(90);
            }
        }
        assert_eq!(keeps(&reply), (90, false), "Vortex changes the user's");
    }

    #[test]
    fn the_hooks_vortex_turns_off_for_the_read_are_not_the_users() {
        let reply = reply();
        assert_eq!(reply["effective"]["disableAllHooks"], json!(true));
        let fields = settings(&reply).fields;
        assert!(!fields.iter().any(|field| field.key == "disableAllHooks"));
    }

    #[test]
    fn a_rule_is_taken_out_of_the_file_that_holds_it() {
        let mut reply = reply();
        for source in reply["sources"].as_array_mut().unwrap() {
            if source["source"] == "localSettings" {
                source["settings"]["permissions"]["allow"] = json!(["Bash(ls:*)", "WebSearch"]);
            }
        }
        let allowed = settings(&reply).allowed;
        let rule = allowed.iter().find(|kept| kept.rule == "WebSearch");
        let rule = rule.unwrap();
        assert_eq!(rule.kept_in, Some(HookScope::Project));

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".claude/settings.local.json");
        std::fs::create_dir(dir.path().join(".claude")).unwrap();
        let kept =
            json!({ "permissions": { "allow": ["Bash(ls:*)", "WebSearch"], "deny": ["Read"] } });
        std::fs::write(&file, kept.to_string()).unwrap();
        forget_rule(dir.path(), rule).unwrap();
        let left: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            left,
            json!({ "permissions": { "allow": ["Bash(ls:*)"], "deny": ["Read"] } })
        );
    }

    #[test]
    fn a_change_is_written_keeping_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"theme":"dark","env":{"A":"1"}}"#).unwrap();
        write_in(&file, "includeCoAuthoredBy", Some(json!(false))).unwrap();
        write_in(&file, "env.A", None).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(
            text,
            "{\n  \"theme\": \"dark\",\n  \"includeCoAuthoredBy\": false\n}\n"
        );
        std::fs::write(&file, "not json").unwrap();
        assert!(write_in(&file, "theme", None).is_err(), "left alone");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "not json");
    }
}
