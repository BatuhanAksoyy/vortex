//! Replays reading Codex's settings and changing one, as the settings page
//! does: `config/read` typed by the CLI's schema, then `config/value/write`.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod config {
    use std::path::Path;

    use serde_json::{Value, json};
    use vortex_agent::{FieldKind, HarnessField};
    use vortex_agent_codex::config::{definitions, read_params, settings, write_params};

    fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        std::fs::read_to_string(path).unwrap()
    }

    /// The capture's records, as direction and message.
    fn records() -> Vec<(String, Value)> {
        let text = fixture("config.jsonl");
        let lines = text
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        lines
            .map(|record| {
                (
                    record["dir"].as_str().unwrap().to_owned(),
                    record["msg"].clone(),
                )
            })
            .collect()
    }

    fn schema() -> serde_json::Map<String, Value> {
        definitions(&serde_json::from_str(&fixture("config-schema.json")).unwrap())
    }

    /// The results Codex answered with, in order.
    fn answers() -> Vec<Value> {
        records()
            .into_iter()
            .filter(|(dir, msg)| dir == "out" && msg.get("id").is_some())
            .map(|(_, msg)| msg["result"].clone())
            .collect()
    }

    fn sent(method: &str) -> Vec<Value> {
        records()
            .into_iter()
            .filter(|(dir, msg)| dir == "in" && msg["method"] == method)
            .map(|(_, msg)| msg["params"].clone())
            .collect()
    }

    fn named<'a>(fields: &'a [HarnessField], key: &str) -> &'a HarnessField {
        fields.iter().find(|field| field.key == key).unwrap()
    }

    #[test]
    fn settings_are_typed_by_the_schema_and_valued_by_the_config() {
        let read = &answers()[1];
        let fields = settings(read, &schema()).fields;
        let model = named(&fields, "model");
        assert_eq!(
            (&model.kind, &model.value),
            (&FieldKind::Text, &json!("gpt-6-luna"))
        );
        assert!(model.editable());
        let sandbox = named(&fields, "sandbox_mode");
        assert_eq!(
            sandbox.kind,
            FieldKind::Choice(vec![
                "read-only".into(),
                "workspace-write".into(),
                "danger-full-access".into()
            ])
        );
        assert_eq!(sandbox.value, Value::Null, "unset");
        let set = fields.iter().filter(|field| field.set);
        let set: Vec<&str> = set.map(|field| field.key.as_str()).collect();
        assert_eq!(
            set,
            ["model", "tui.notifications"],
            "the others hold Codex's own defaults"
        );
        // A union of named values and an object offers the named values.
        let approval = named(&fields, "approval_policy");
        assert!(
            matches!(&approval.kind, FieldKind::Choice(values) if values.contains(&"never".to_owned()))
        );
        // An object's own scalars, one level down.
        let network = named(&fields, "sandbox_workspace_write.network_access");
        assert_eq!(network.kind, FieldKind::Toggle);
        // One the schema does not describe is typed by its value.
        let notifications = named(&fields, "tui.notifications");
        assert_eq!(
            (&notifications.kind, &notifications.value),
            (&FieldKind::Toggle, &json!(false))
        );
        assert!(
            fields.windows(2).all(|pair| pair[0].key < pair[1].key),
            "sorted"
        );
    }

    #[test]
    fn a_change_is_written_and_read_back() {
        let writes = sent("config/value/write");
        assert_eq!(
            writes[0],
            write_params("model_reasoning_effort", Some(&json!("high")))
        );
        assert_eq!(writes[2], write_params("model", None), "null takes it out");
        let reads = sent("config/read");
        assert_eq!(
            reads[0]["includeLayers"],
            read_params(Path::new("/work"))["includeLayers"]
        );
        let after = settings(&answers()[5], &schema()).fields;
        assert_eq!(named(&after, "model").value, Value::Null);
        assert_eq!(named(&after, "model_reasoning_effort").value, json!("high"));
        assert_eq!(named(&after, "tui.notifications").value, json!(true));
    }
}
