//! The MCP servers of a session: how they stand, which the CLI tells as a
//! session starts and in full when asked, and turning one on or off.

use serde::Deserialize;
use serde_json::{Value, json};
use vortex_agent::{AgentEvent, McpChange, McpServer, McpStatus};

use crate::wire;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    mcp_servers: Vec<Server>,
}

#[derive(Deserialize)]
struct Server {
    name: String,
    #[serde(default)]
    status: String,
    error: Option<String>,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    tools: Vec<Tool>,
}

#[derive(Deserialize)]
struct Tool {
    name: String,
}

pub(crate) fn from_reply(response: Value) -> Option<AgentEvent> {
    let listed: Listed = serde_json::from_value(response)
        .map_err(|error| log::warn!("unreadable MCP servers: {error}"))
        .ok()?;
    let servers = listed.mcp_servers.into_iter().map(|server| McpServer {
        status: status(&server.status),
        error: server.error,
        scope: server.scope,
        tools: server.tools.into_iter().map(|tool| tool.name).collect(),
        name: server.name,
    });
    Some(AgentEvent::McpServers(servers.collect()))
}

/// The servers as a session's first line names them.
pub(crate) fn at_start(servers: &[wire::McpServer]) -> AgentEvent {
    let servers = servers.iter().map(|server| McpServer {
        name: server.name.clone(),
        status: status(&server.status),
        ..McpServer::default()
    });
    AgentEvent::McpServers(servers.collect())
}

/// The request that makes `change` to the server `name`.
pub(crate) fn request(name: &str, change: McpChange) -> Value {
    match change {
        McpChange::Turn(on) => {
            json!({ "subtype": "mcp_toggle", "serverName": name, "enabled": on })
        }
        McpChange::Reconnect => json!({ "subtype": "mcp_reconnect", "serverName": name }),
    }
}

fn status(name: &str) -> McpStatus {
    match name {
        "connected" => McpStatus::Connected,
        "needs-auth" => McpStatus::NeedsSignIn,
        "failed" => McpStatus::Failed,
        "disabled" => McpStatus::Off,
        _ => McpStatus::Pending,
    }
}
