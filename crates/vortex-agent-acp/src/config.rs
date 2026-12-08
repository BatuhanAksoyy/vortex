use std::io::Write as _;

use anyhow::{Context as _, bail};
use serde_json::{Value, json};
use tempfile::NamedTempFile;
use vortex_agent::{SessionSpec, ToolServer};

const CONFIG: &str = "OPENCODE_CONFIG_CONTENT";

pub fn prepare(spec: &mut SessionSpec) -> anyhow::Result<Option<NamedTempFile>> {
    if spec.fork {
        bail!("OpenCode sessions cannot be forked from Vortex");
    }
    let previous = spec
        .env
        .iter()
        .rev()
        .find(|(key, _)| key == CONFIG)
        .map(|(_, value)| value.clone())
        .or_else(|| std::env::var(CONFIG).ok());
    let mut config: Value = previous
        .map_or_else(|| Ok(json!({})), |text| serde_json::from_str(&text))
        .context("cannot read OPENCODE_CONFIG_CONTENT")?;
    if !config.is_object() {
        bail!("OPENCODE_CONFIG_CONTENT must be a JSON object");
    }
    permissions(&mut config);
    tool_permissions(&mut config, spec.tools.as_ref())?;
    let file = instructions(&mut config, spec)?;
    spec.env.push((CONFIG.to_owned(), config.to_string()));
    Ok(file)
}

fn permissions(config: &mut Value) {
    // Plan can switch to Build later, so its process starts with prompts enabled.
    let rule = json!({"bash": "ask", "edit": "ask"});
    match &mut config["permission"] {
        Value::Object(existing) => {
            for (name, setting) in rule.as_object().into_iter().flatten() {
                existing
                    .entry(name.clone())
                    .or_insert_with(|| setting.clone());
            }
        }
        permission @ Value::Null => *permission = rule,
        _ => {}
    }
}

fn tool_permissions(config: &mut Value, tools: Option<&ToolServer>) -> anyhow::Result<()> {
    let Some(tools) = tools.filter(|tools| !tools.asking.is_empty()) else {
        return Ok(());
    };
    if config["permissions"].is_null() {
        config["permissions"] = json!([]);
    }
    let rules = config["permissions"]
        .as_array_mut()
        .context("OpenCode permissions must be an array")?;
    let server = tool_name(&tools.name);
    rules.splice(
        0..0,
        tools.asking.iter().map(|name| {
            let action = format!("{server}_{}", tool_name(name));
            json!({"action": action, "resource": "*", "effect": "ask"})
        }),
    );
    Ok(())
}

fn tool_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn instructions(config: &mut Value, spec: &SessionSpec) -> anyhow::Result<Option<NamedTempFile>> {
    let tools = spec.tools.as_ref().map(|tools| {
        tools.instructions().replace(
            &format!("mcp__{}__", tools.name),
            &format!("tools.{}.", tools.name),
        )
    });
    let Some(text) = tools
        .into_iter()
        .chain(spec.handoff.clone())
        .reduce(|first, second| format!("{first}\n\n{second}"))
    else {
        return Ok(None);
    };
    let mut file = tempfile::Builder::new().suffix(".md").tempfile()?;
    file.write_all(text.as_bytes())?;
    let paths = config["instructions"].take();
    let mut paths = match paths {
        Value::Null => Vec::new(),
        Value::Array(paths) => paths,
        _ => bail!("OpenCode instructions must be an array of paths"),
    };
    paths.push(json!(file.path()));
    config["instructions"] = json!(paths);
    Ok(Some(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_bridges_command_tools_ask_without_replacing_user_rules() {
        let user_rule = json!({"action": "webfetch", "resource": "*", "effect": "deny"});
        let mut config = json!({"permissions": [user_rule]});
        let tools = ToolServer {
            name: "vortex".into(),
            command: "vortex".into(),
            args: Vec::new(),
            env: Vec::new(),
            commits: false,
            commit_directives: Vec::new(),
            tools: vec![
                "page_title".into(),
                "terminal_run".into(),
                "terminal_send".into(),
            ],
            asking: vec!["terminal_run".into(), "terminal_send".into()],
        };
        tool_permissions(&mut config, Some(&tools)).unwrap();
        assert_eq!(
            config["permissions"],
            json!([
                {"action": "vortex_terminal_run", "resource": "*", "effect": "ask"},
                {"action": "vortex_terminal_send", "resource": "*", "effect": "ask"},
                user_rule,
            ])
        );
    }
}
