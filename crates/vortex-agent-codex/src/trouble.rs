//! What goes wrong beside a turn: a server that does not answer, an MCP
//! server that did not start, and the warnings Codex gives.

use serde_json::Value;
use vortex_agent::{AgentEvent, Retry, RetryCause};

/// `error`: only one Codex gets over by asking again is told here. The end
/// of the turn tells the one it gave up on.
pub fn retrying(params: &Value) -> Option<AgentEvent> {
    if params["willRetry"] != true {
        return None;
    }
    let error = &params["error"];
    // "Reconnecting... 2/5": the count is in the words alone.
    let message = error["message"].as_str().unwrap_or_default();
    let count = message.split_whitespace().next_back()?;
    let (attempt, of) = count.split_once('/').unwrap_or((count, ""));
    // `{"responseStreamDisconnected": {"httpStatusCode": 503}}`, by any of
    // several names.
    let info = error["codexErrorInfo"].as_object();
    let status = info
        .and_then(|info| info.values().next())
        .and_then(|told| told["httpStatusCode"].as_u64())
        .and_then(|status| u16::try_from(status).ok());
    Some(AgentEvent::Retrying(Retry {
        cause: RetryCause::of_status(status),
        attempt: attempt.parse().unwrap_or(1),
        of: of.parse().ok(),
        at: None,
    }))
}

/// `mcpServer/startupStatus/updated`, for one that failed.
pub fn server_not_started(params: &Value) -> Option<AgentEvent> {
    if params["status"] != "failed" {
        return None;
    }
    let name = params["name"].as_str()?;
    let why = params["error"].as_str().unwrap_or("no reason given");
    Some(AgentEvent::Warning(format!(
        "The MCP server {name} did not start: {why}"
    )))
}

/// `warning` and `configWarning`, which word theirs under different names.
pub fn warning(params: &Value) -> Option<AgentEvent> {
    let told = params["message"].as_str().or(params["summary"].as_str())?;
    Some(AgentEvent::Warning(told.to_owned()))
}
