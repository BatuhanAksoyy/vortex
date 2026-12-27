//! Replies to the control requests Vortex sends (initialize, model, mode and
//! effort changes, context usage), and the CLI's names for permission modes
//! and efforts.

use serde::Deserialize;
use serde_json::Value;
use vortex_agent::{
    AgentEvent, Boosts, ContextCategory, ContextKind, ContextUsage, Effort, ModelOption,
    PermissionMode, SessionInfo, SlashCommand,
};

use crate::{account::WireAccount, agent_types, wire::WireCommand};

/// What a sent request asked for, so its reply can be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    Initialize,
    Model,
    Mode,
    /// The effort set, which the reply confirms without naming it.
    Effort(Effort),
    Settings,
    Context,
    Usage,
    Models,
    /// Read by the translator, which keeps the skills' other names.
    Skills,
    Hooks,
    Mcp,
    McpChange,
    /// To stop the subagent this call started.
    Stop(String),
}

pub fn mode_name(mode: PermissionMode) -> &'static str {
    match mode {
        // The start-up flag accepts "manual" but not "default"; mode changes
        // accept both.
        PermissionMode::AskBeforeEdits => "manual",
        PermissionMode::EditAutomatically => "acceptEdits",
        PermissionMode::Plan => "plan",
        PermissionMode::Auto => "auto",
        PermissionMode::DontAsk => "dontAsk",
        PermissionMode::BypassPermissions => "bypassPermissions",
    }
}

pub fn parse_mode(name: &str) -> Option<PermissionMode> {
    Some(match name {
        "default" | "manual" => PermissionMode::AskBeforeEdits,
        "acceptEdits" => PermissionMode::EditAutomatically,
        "plan" => PermissionMode::Plan,
        "auto" => PermissionMode::Auto,
        "dontAsk" => PermissionMode::DontAsk,
        "bypassPermissions" => PermissionMode::BypassPermissions,
        _ => return None,
    })
}

pub fn effort_name(effort: Effort) -> &'static str {
    match effort {
        Effort::Low => "low",
        Effort::Medium => "medium",
        Effort::High => "high",
        Effort::Xhigh => "xhigh",
        Effort::Max => "max",
    }
}

pub fn parse_effort(name: &str) -> Option<Effort> {
    Some(match name {
        "low" => Effort::Low,
        "medium" => Effort::Medium,
        "high" => Effort::High,
        "xhigh" => Effort::Xhigh,
        "max" => Effort::Max,
        _ => return None,
    })
}

#[derive(Deserialize)]
struct ModelList {
    #[serde(default)]
    models: Vec<WireModel>,
}

#[derive(Deserialize)]
struct Initialized {
    #[serde(default)]
    models: Vec<WireModel>,
    #[serde(default)]
    current_permission_mode: String,
    account: Option<WireAccount>,
    #[serde(default)]
    commands: Vec<WireCommand>,
    #[serde(default)]
    agents: Vec<agent_types::WireType>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireModel {
    value: String,
    #[serde(default)]
    resolved_model: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    supported_effort_levels: Vec<String>,
    #[serde(default)]
    supports_fast_mode: bool,
}

/// The `get_settings` reply's values in use, after the CLI resolved each
/// model's own defaults; the merged settings files are not what applies.
#[derive(Deserialize)]
struct Settings {
    applied: Applied,
}

#[derive(Deserialize)]
struct Applied {
    effort: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireContext {
    total_tokens: u64,
    max_tokens: u64,
    percentage: Option<u64>,
    #[serde(default)]
    categories: Vec<WireCategory>,
}

#[derive(Deserialize)]
struct WireCategory {
    name: String,
    tokens: u64,
    #[serde(default)]
    kind: String,
}

/// The event a successful reply means, if any.
pub fn on_success(asked: &Asked, response: Value) -> Option<AgentEvent> {
    match asked {
        Asked::Initialize => ready(response),
        Asked::Model => {
            let model = response.get("model")?.as_str()?.to_owned();
            Some(AgentEvent::ModelChanged(model))
        }
        // The CLI announces a mode in a status line too, but only when it was
        // not in it already.
        Asked::Mode => {
            let mode = parse_mode(response.get("mode")?.as_str()?)?;
            Some(AgentEvent::ModeChanged(mode))
        }
        Asked::Skills | Asked::Stop(_) => None,
        Asked::McpChange => Some(AgentEvent::McpChanged),
        Asked::Effort(effort) => Some(AgentEvent::EffortChanged(Some(*effort))),
        Asked::Settings => {
            let settings: Settings = decode(response)?;
            let effort = settings.applied.effort.as_deref().and_then(parse_effort);
            Some(AgentEvent::EffortChanged(effort))
        }
        Asked::Hooks | Asked::Mcp | Asked::Models | Asked::Usage | Asked::Context => {
            looked_up(asked, response)
        }
    }
}

fn ready(response: Value) -> Option<AgentEvent> {
    let init: Initialized = decode(response)?;
    Some(AgentEvent::Ready(SessionInfo {
        models: init.models.into_iter().map(model_option).collect(),
        mode: parse_mode(&init.current_permission_mode).unwrap_or_default(),
        signed_out: init
            .account
            .as_ref()
            .is_some_and(WireAccount::is_signed_out),
        account: init.account.and_then(WireAccount::known),
        commands: slash_commands(init.commands),
        agent_types: init
            .agents
            .into_iter()
            .map(agent_types::WireType::kind)
            .collect(),
    }))
}

/// What the reply to a request that only reads says.
fn looked_up(asked: &Asked, response: Value) -> Option<AgentEvent> {
    match asked {
        Asked::Mcp => crate::mcp::from_reply(response),
        Asked::Hooks => crate::hooks::from_reply(response).map(AgentEvent::Hooks),
        Asked::Usage => crate::usage::from_reply(&response).map(AgentEvent::Usage),
        Asked::Models => {
            let list: ModelList = decode(response)?;
            let models = list.models.into_iter().map(model_option).collect();
            Some(AgentEvent::ModelsChanged(models))
        }
        Asked::Context => {
            let context: WireContext = decode(response)?;
            Some(AgentEvent::ContextUsage(ContextUsage {
                used_tokens: context.total_tokens,
                max_tokens: context.max_tokens,
                percent: context.percentage,
                categories: context.categories.into_iter().map(category).collect(),
            }))
        }
        _ => None,
    }
}

/// The commands a message can run. Internal ones (`__name`) and ones whose
/// listed name holds a space (MCP prompts, listed as `server:prompt (MCP)`)
/// cannot be typed as `/name` and are left out.
pub fn slash_commands(commands: Vec<WireCommand>) -> Vec<SlashCommand> {
    commands
        .into_iter()
        .filter(|command| {
            !command.name.is_empty()
                && !command.name.starts_with("__")
                && !command.name.contains(char::is_whitespace)
        })
        .map(|command| SlashCommand {
            name: command.name,
            description: command.description,
            argument_hint: command.argument_hint,
            aliases: command.aliases,
        })
        .collect()
}

fn category(category: WireCategory) -> ContextCategory {
    let kind = match category.kind.as_str() {
        "deferred" => ContextKind::Deferred,
        "buffer" => ContextKind::Buffer,
        "free" => ContextKind::Free,
        _ => ContextKind::Used,
    };
    ContextCategory {
        name: category.name,
        tokens: category.tokens,
        kind,
    }
}

/// Adds what `boosts` needs to the arguments' `--settings`. The CLI turns
/// fast mode on for a program only this way, and ultracode needs its
/// workflows. They join the settings already there: of two `--settings` one
/// would be lost, maybe the one that refuses the agent's own commits.
pub fn add_boosts(args: &mut Vec<String>, boosts: Boosts) {
    if boosts == Boosts::default() {
        return;
    }
    let given = args.iter().position(|arg| arg == "--settings");
    let mut settings = given
        .and_then(|flag| args.get(flag + 1))
        .and_then(|text| serde_json::from_str::<serde_json::Map<String, Value>>(text).ok())
        .unwrap_or_default();
    if boosts.fast {
        settings.insert("fastMode".into(), true.into());
    }
    if boosts.ultracode {
        settings.insert("ultracode".into(), true.into());
        settings.insert("enableWorkflows".into(), true.into());
    }
    let settings = Value::Object(settings).to_string();
    match given.and_then(|flag| args.get_mut(flag + 1)) {
        Some(value) => *value = settings,
        None => args.extend(["--settings".to_owned(), settings]),
    }
}

fn model_option(model: WireModel) -> ModelOption {
    let name = if model.display_name.is_empty() {
        model.value.clone()
    } else {
        model.display_name
    };
    ModelOption {
        fast: model.supports_fast_mode,
        resolved: if model.resolved_model.is_empty() {
            model.value.clone()
        } else {
            model.resolved_model
        },
        id: model.value,
        name,
        description: model.description,
        efforts: model
            .supported_effort_levels
            .iter()
            .filter_map(|name| parse_effort(name))
            .collect(),
    }
}

pub fn decode<T: for<'de> Deserialize<'de>>(response: Value) -> Option<T> {
    serde_json::from_value(response)
        .map_err(|error| log::warn!("unreadable control reply: {error}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_round_trips_through_its_cli_name() {
        for mode in [
            PermissionMode::AskBeforeEdits,
            PermissionMode::EditAutomatically,
            PermissionMode::Plan,
            PermissionMode::Auto,
            PermissionMode::DontAsk,
            PermissionMode::BypassPermissions,
        ] {
            assert_eq!(parse_mode(mode_name(mode)), Some(mode));
        }
        assert_eq!(parse_mode("manual"), Some(PermissionMode::AskBeforeEdits));
        assert_eq!(parse_mode("unknown"), None);
    }

    #[test]
    fn every_effort_round_trips_through_its_cli_name() {
        for effort in [
            Effort::Low,
            Effort::Medium,
            Effort::High,
            Effort::Xhigh,
            Effort::Max,
        ] {
            assert_eq!(parse_effort(effort_name(effort)), Some(effort));
        }
        assert_eq!(parse_effort("ultracode"), None);
    }

    #[test]
    fn commands_that_cannot_be_typed_are_left_out() {
        let listed = |name: &str| WireCommand {
            name: name.into(),
            description: String::new(),
            argument_hint: String::new(),
            aliases: Vec::new(),
        };
        let names: Vec<String> = slash_commands(vec![
            listed("compact"),
            listed("__remote-workflow"),
            listed("kicad:via_usage (MCP)"),
            listed("antigravity:delegate"),
        ])
        .into_iter()
        .map(|command| command.name)
        .collect();
        assert_eq!(names, ["compact", "antigravity:delegate"]);
    }

    #[test]
    fn boosts_join_the_settings_already_given() {
        let both = Boosts {
            fast: true,
            ultracode: true,
        };
        let mut args = vec![
            "--settings".to_owned(),
            r#"{"permissions":{"deny":["Bash(git push:*)"]}}"#.to_owned(),
        ];
        add_boosts(&mut args, both);
        assert_eq!(args.len(), 2, "one --settings");
        let settings: Value = serde_json::from_str(&args[1]).unwrap();
        assert_eq!(settings["fastMode"], true);
        assert_eq!(settings["ultracode"], true);
        assert_eq!(settings["permissions"]["deny"][0], "Bash(git push:*)");

        let mut alone = Vec::new();
        add_boosts(&mut alone, Boosts::default());
        assert_eq!(alone, Vec::<String>::new());
        add_boosts(&mut alone, both);
        assert_eq!(alone[0], "--settings");
    }

    #[test]
    fn a_model_says_whether_it_has_a_fast_mode() {
        let listed = |json| model_option(serde_json::from_value(json).unwrap());
        let fast = serde_json::json!({"value": "opus", "supportsFastMode": true});
        assert!(listed(fast).fast);
        assert!(!listed(serde_json::json!({"value": "haiku"})).fast);
    }
}
