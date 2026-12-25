//! A subagent's card as a phone shows it: one row, with how it is doing as
//! its first line and, opened, what it is, its report and its steps.

use std::path::Path;

use vortex_agent::SubagentEnd;

use super::remote::RowStatus;
use crate::{
    subagent_view, tool_format,
    transcript::{Step, Subagent, Subagents},
};

/// Steps after this many are left out, the latest kept.
const STEPS: usize = 30;

/// Its title, detail and status.
pub(super) fn row(
    agent: &Subagent,
    agents: &Subagents,
    root: &Path,
) -> (String, String, RowStatus) {
    let title = if agent.description.is_empty() {
        "Agent".to_owned()
    } else {
        format!("Agent: {}", agent.description)
    };
    let mut lines = vec![subagent_view::full_status(agent, agents)];
    lines.extend(subagent_view::identity(agent));
    // The report before the steps: a long detail is cut at its end.
    let report = agent
        .summary
        .clone()
        .or_else(|| agent.result.as_ref().map(|result| result.output.clone()))
        .filter(|report| !report.trim().is_empty());
    if let Some(report) = report {
        lines.push(String::new());
        lines.push("Report:".to_owned());
        lines.push(report);
    }
    let skipped = agent.steps.len().saturating_sub(STEPS);
    let steps: Vec<String> = agent.steps[skipped..]
        .iter()
        .map(|step| step_line(step, agents, root))
        .collect();
    if !steps.is_empty() {
        lines.push(String::new());
        lines.push(if skipped > 0 {
            format!("Steps (the last {STEPS} of {}):", agent.steps.len())
        } else {
            "Steps:".to_owned()
        });
        lines.extend(steps);
    }
    let status = match agent.end {
        None => RowStatus::Pending,
        Some(SubagentEnd::Completed) => RowStatus::Ok,
        Some(SubagentEnd::Failed | SubagentEnd::Stopped) => RowStatus::Error,
    };
    (title, lines.join("\n"), status)
}

fn step_line(step: &Step, agents: &Subagents, root: &Path) -> String {
    let first = |text: &str| {
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default()
            .to_owned()
    };
    match step {
        Step::Tool { call, result } => {
            let failed = result.as_ref().is_some_and(|result| result.is_error);
            let output = result.as_ref().filter(|result| !result.is_error);
            let output = output.map(|result| result.output.as_str());
            let what = first(&tool_format::told(call, output, root));
            let mark = if failed { " (failed)" } else { "" };
            format!("• {} {what}{mark}", tool_format::title(&call.name))
        }
        Step::Text(text) => format!("• {}", first(text)),
        Step::Message(text) => format!("• Message: {}", first(text)),
        Step::Subagent(id) => agents.get(*id).map_or_else(
            || "• Agent".to_owned(),
            |inner| format!("• Agent: {}", inner.description),
        ),
    }
}
