//! Vortex's own MCP server, as the CLI takes it.

use serde_json::{Map, Value, json};
use std::io::Write as _;

use anyhow::Context as _;
use vortex_agent::ToolServer;

pub(super) fn session_args(
    tools: Option<&ToolServer>,
    handoff: Option<&str>,
    windows: bool,
) -> anyhow::Result<(Vec<String>, Option<tempfile::TempPath>)> {
    let mut extra = match (tools, handoff) {
        (Some(server), handoff) => args(server, handoff),
        (None, Some(handoff)) => vec!["--append-system-prompt".to_owned(), handoff.to_owned()],
        (None, None) => Vec::new(),
    };
    // Windows limits the entire command line. Keep the combined tool
    // instructions and conversation together in the one prompt Claude reads.
    let prompt = if windows && handoff.is_some() {
        Some(prompt_file(&mut extra).context("cannot prepare Claude handoff")?)
    } else {
        None
    };
    Ok((extra, prompt))
}

fn prompt_file(args: &mut [String]) -> anyhow::Result<tempfile::TempPath> {
    let pair = args
        .windows(2)
        .position(|pair| pair[0] == "--append-system-prompt")
        .context("missing Claude prompt")?;
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(args[pair + 1].as_bytes())?;
    let path = file.into_temp_path();
    args[pair] = "--append-system-prompt-file".into();
    path.to_str()
        .context("invalid prompt file path")?
        .clone_into(&mut args[pair + 1]);
    Ok(path)
}

/// The CLI's settings while Vortex commits: no line crediting Claude, and its
/// own `git commit` and `git push` refused. A deny rule holds in every
/// permission mode, bypass too, so it is given only then.
fn settings() -> Value {
    json!({
        "attribution": {"commit": "", "pr": ""},
        // What older CLIs read instead of `attribution`.
        "includeCoAuthoredBy": false,
        "permissions": {"deny": ["Bash(git commit:*)", "Bash(git push:*)"]},
    })
}

/// Added to the user's own servers, whose tools Vortex leaves to the CLI's
/// rules. Most of Vortex's tools the CLI does not ask about: Vortex asks the
/// user itself about what matters, such as which sites the browser may open.
/// The ones that run commands are left out of the allowed list, so the CLI
/// decides on them as on its own commands: by its mode (Auto's checks too)
/// and its rules.
/// The CLI's arguments for `server`; `handoff` goes after its instructions,
/// as the CLI takes one appended prompt.
fn args(server: &ToolServer, handoff: Option<&str>) -> Vec<String> {
    let env: Map<String, Value> = server
        .env
        .iter()
        .map(|(name, value)| (name.clone(), value.clone().into()))
        .collect();
    let config = json!({"mcpServers": {&server.name: {
        "type": "stdio",
        "command": server.command,
        "args": server.args,
        "env": env,
    }}});
    let mut args = vec![
        "--mcp-config".to_owned(),
        config.to_string(),
        "--allowedTools".to_owned(),
        allowed(server),
        "--append-system-prompt".to_owned(),
        handoff.map_or_else(
            || server.instructions(),
            |handoff| format!("{}\n\n{handoff}", server.instructions()),
        ),
    ];
    if server.commits {
        args.extend(["--settings".to_owned(), settings().to_string()]);
    } else {
        args.extend([
            "--disallowedTools".to_owned(),
            format!("mcp__{}__commit", server.name),
        ]);
    }
    args
}

/// Vortex's tools that run unasked, as the CLI names them.
fn allowed(server: &ToolServer) -> String {
    let name = &server.name;
    if server.tools.is_empty() {
        return format!("mcp__{name}");
    }
    let unasked = server
        .tools
        .iter()
        .filter(|tool| !server.asking.contains(tool));
    let allowed: Vec<String> = unasked.map(|tool| format!("mcp__{name}__{tool}")).collect();
    allowed.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> ToolServer {
        ToolServer {
            name: "vortex".into(),
            command: "/Applications/Vortex".into(),
            args: vec!["mcp".into()],
            env: vec![("VORTEX_BRIDGE_TOKEN".into(), "abc".into())],
            commits: true,
            commit_directives: vec!["Write in English.".into()],
            tools: vec!["browser_click".into(), "terminal_run".into()],
            asking: vec!["terminal_run".into()],
        }
    }

    #[test]
    fn a_long_windows_handoff_is_readable_until_the_session_drops() {
        let text = "İstanbul 🦀 \"quoted\"\n".repeat(3000);
        let server = server();
        let (extra, file) = session_args(Some(&server), Some(&text), true).unwrap();
        assert!(!extra.iter().any(|arg| arg.contains(&text)));
        let extra = &extra[4..];
        assert_eq!(extra[0], "--append-system-prompt-file");
        let path = std::path::Path::new(&extra[1]);
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            format!("{}\n\n{text}", server.instructions())
        );
        drop(file);
        assert!(!path.exists());
    }

    #[test]
    fn the_server_is_named_and_its_tools_allowed() {
        let server = server();
        let [
            flag,
            config,
            allow,
            allowed,
            prompt,
            told,
            flag_settings,
            settings,
        ] = <[String; 8]>::try_from(args(&server, None)).unwrap();
        assert_eq!(
            (prompt.as_str(), flag_settings.as_str()),
            ("--append-system-prompt", "--settings")
        );
        assert!(told.contains("mcp__vortex__commit"), "{told}");
        assert!(told.ends_with("- Write in English."), "{told}");
        let settings: Value = serde_json::from_str(&settings).unwrap();
        assert_eq!(settings["attribution"]["commit"], "");
        assert_eq!(settings["permissions"]["deny"][0], "Bash(git commit:*)");
        assert_eq!(
            (flag.as_str(), allow.as_str()),
            ("--mcp-config", "--allowedTools")
        );
        let config: Value = serde_json::from_str(&config).unwrap();
        let vortex = &config["mcpServers"]["vortex"];
        assert_eq!(vortex["command"], "/Applications/Vortex");
        assert_eq!(vortex["env"]["VORTEX_BRIDGE_TOKEN"], "abc");
        assert_eq!(
            allowed, "mcp__vortex__browser_click",
            "the CLI asks about the rest"
        );

        let own_git = ToolServer {
            commits: false,
            ..server
        };
        let args = args(&own_git, None);
        assert!(
            !args.contains(&"--settings".to_owned()),
            "git is not refused"
        );
        assert_eq!(
            args[args.len() - 2..],
            ["--disallowedTools", "mcp__vortex__commit"]
        );
        assert!(!args[5].contains("git commit"), "{}", args[5]);
    }
}
