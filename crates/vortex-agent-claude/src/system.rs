//! The CLI's `system` lines: the session starting, its state changing, the
//! commands on offer, and the subagents it runs.

use std::time::{Duration, SystemTime};

use vortex_agent::{AgentEvent, Compaction, Retry, RetryCause};

use crate::{
    control, mcp,
    subagent::{Report, Start, Tasks},
    wire,
};

/// `missing` is what the session was last said to start without: the CLI
/// says so again before every turn.
pub fn events(
    system: wire::System,
    tasks: &mut Tasks,
    missing: &mut Option<String>,
) -> Vec<AgentEvent> {
    let event = match system {
        wire::System::Status {
            permission_mode,
            status,
            compact_result,
        } => {
            return status_events(
                permission_mode.as_deref(),
                status.as_deref(),
                compact_result.as_deref(),
            );
        }
        wire::System::CompactBoundary { compact_metadata } => {
            Some(AgentEvent::Compacted(Compaction {
                automatic: compact_metadata.trigger == "auto",
                before: compact_metadata.pre_tokens,
                after: compact_metadata.post_tokens,
            }))
        }
        wire::System::Init(init) => return started(init, missing),
        wire::System::ApiRetry {
            attempt,
            max_retries,
            retry_delay_ms,
            error_status,
        } => Some(AgentEvent::Retrying(Retry {
            cause: RetryCause::of_status(error_status),
            attempt,
            of: max_retries,
            at: Some(SystemTime::now() + Duration::from_millis(retry_delay_ms)),
        })),
        told @ (wire::System::Informational { .. } | wire::System::ModelRefusalFallback { .. }) => {
            return for_the_user(told);
        }
        wire::System::ThinkingTokens {
            estimated_tokens_delta,
        } => (estimated_tokens_delta > 0)
            .then_some(AgentEvent::ThinkingTokens(estimated_tokens_delta)),
        wire::System::CommandsChanged { commands } => Some(AgentEvent::CommandsChanged(
            control::slash_commands(commands),
        )),
        wire::System::BackgroundTasksChanged { tasks: running } => tasks.background(running.len()),
        wire::System::Other => None,
        task => task_event(task, tasks),
    };
    event.into_iter().collect()
}

fn started(init: wire::Init, missing: &mut Option<String>) -> Vec<AgentEvent> {
    let now = not_loaded(&init.mcp_servers, &init.plugin_errors);
    let told = now.clone().filter(|_| now != *missing);
    *missing = now;
    let started = AgentEvent::Started {
        session_id: init.session_id,
        model: init.model,
        cli_version: init.claude_code_version,
    };
    let told = told.map(AgentEvent::Warning);
    let servers = mcp::at_start(&init.mcp_servers);
    [started, servers].into_iter().chain(told).collect()
}

/// What the CLI has to say to the user.
fn for_the_user(system: wire::System) -> Vec<AgentEvent> {
    match system {
        wire::System::Informational { content, level } => {
            said(content, &level).into_iter().collect()
        }
        wire::System::ModelRefusalFallback {
            content,
            fallback_model,
            scope,
        } => another_answers(&content, fallback_model, &scope),
        _ => Vec::new(),
    }
}

fn said(content: String, level: &str) -> Option<AgentEvent> {
    match level {
        _ if content.trim().is_empty() => None,
        "warning" | "error" => Some(AgentEvent::Warning(content)),
        _ => Some(AgentEvent::Note(content)),
    }
}

/// The model declined, and `model` answers in its place: a subagent's or a
/// side question's only then, else for good.
fn another_answers(why: &str, model: String, scope: &str) -> Vec<AgentEvent> {
    // After the reason comes the kind of refusal, as a code.
    let why = why.split("\n\n").next().unwrap_or_default().trim();
    let told = (!why.is_empty()).then(|| AgentEvent::Warning(why.to_owned()));
    let changed = (scope != "local").then_some(AgentEvent::ModelChanged(model));
    told.into_iter().chain(changed).collect()
}

/// What the session starts without though it is set up, in one line. A
/// server that waits for a sign-in is left out: Claude's own connectors do
/// so for good.
fn not_loaded(servers: &[wire::McpServer], plugins: &[wire::PluginError]) -> Option<String> {
    let servers = servers.iter().filter(|server| server.status == "failed");
    let servers = servers.map(|server| format!("the MCP server {}", server.name));
    let plugins = plugins
        .iter()
        .map(|error| format!("the plugin {} ({})", error.plugin, error.message));
    let missing: Vec<String> = servers.chain(plugins).collect();
    (!missing.is_empty()).then(|| format!("Did not load: {}", missing.join(", ")))
}

/// What a `status` line says: a new permission mode, compacting under way,
/// or how compacting went.
fn status_events(
    permission_mode: Option<&str>,
    status: Option<&str>,
    compact_result: Option<&str>,
) -> Vec<AgentEvent> {
    let mode = permission_mode
        .and_then(control::parse_mode)
        .map(AgentEvent::ModeChanged);
    let compacting = (status == Some("compacting")).then_some(AgentEvent::Compacting(true));
    let compacted = compact_result.map(|result| {
        if result == "success" {
            vec![AgentEvent::Compacting(false)]
        } else {
            vec![AgentEvent::Compacting(false), AgentEvent::CompactFailed]
        }
    });
    mode.into_iter()
        .chain(compacting)
        .chain(compacted.into_iter().flatten())
        .collect()
}

/// A subagent's or other task's start, progress or end.
fn task_event(system: wire::System, tasks: &mut Tasks) -> Option<AgentEvent> {
    match system {
        wire::System::TaskStarted {
            task_id,
            tool_use_id,
            description,
            prompt,
            subagent_type,
            task_type,
        } => tasks.started(Start {
            task: task_id,
            call: tool_use_id,
            description,
            kind: subagent_type,
            task_type,
            prompt,
        }),
        wire::System::TaskProgress {
            task_id,
            tool_use_id,
            description,
            usage,
        } => tasks.progress(task_id.as_deref(), tool_use_id, description, &usage),
        wire::System::TaskNotification {
            task_id,
            tool_use_id,
            status,
            summary,
            usage,
        } => tasks.finished(Report {
            task: task_id.as_deref(),
            call: tool_use_id,
            status: &status,
            summary,
            usage: usage.as_ref(),
        }),
        _ => None,
    }
}

/// Only `/clear` is known to empty the conversation. Another trigger keeps
/// the transcript: wrongly keeping history is harmless, wrongly wiping what
/// the user can see is not.
pub fn conversation_reset(trigger: &str) -> Vec<AgentEvent> {
    if trigger == "clear" {
        vec![AgentEvent::ConversationReset]
    } else {
        log::warn!("session reset by {trigger:?} kept the transcript");
        Vec::new()
    }
}
