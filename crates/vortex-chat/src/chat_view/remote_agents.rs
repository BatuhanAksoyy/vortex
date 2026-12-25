//! A subagent's card as a phone shows it: one row, with how it is doing as
//! its first line and, opened, what it is, its report and its steps; and the
//! list of them all.

use std::path::Path;

use vortex_agent::SubagentEnd;

use super::{ChatView, agents_dialog::tree, remote_rows::RowStatus};
use crate::{
    subagent_view, tool_format,
    transcript::{Step, Subagent, Subagents},
};

/// Steps after this many are left out, the latest kept.
const STEPS: usize = 30;

/// A subagent in the list of them, below the one that started it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteAgent {
    pub id: u64,
    pub depth: usize,
    pub name: String,
    pub status: RowStatus,
    pub says: String,
    pub stops: bool,
}

impl ChatView {
    /// Every subagent, as the desktop's list has them.
    #[must_use]
    pub fn remote_agents(&self) -> Vec<RemoteAgent> {
        tree::rows(self.transcript.subagents(), &[])
            .into_iter()
            .map(|row| RemoteAgent {
                id: row.agent.id,
                depth: row.depth,
                name: name(row.agent).to_owned(),
                status: state(row.agent),
                says: subagent_view::status(row.agent),
                stops: row.agent.end.is_none() && row.agent.stop.is_none(),
            })
            .collect()
    }

    /// Stops subagent `id` and not the turn.
    pub fn remote_stop_agent(
        &mut self,
        id: u64,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Result<(), String> {
        let agent = self.transcript.subagents().get(id);
        if agent.is_none_or(|agent| agent.end.is_some()) {
            return Err("That agent has ended.".to_owned());
        }
        self.stop_subagent(id, cx);
        Ok(())
    }
}

fn name(agent: &Subagent) -> &str {
    if agent.description.is_empty() {
        "Agent"
    } else {
        &agent.description
    }
}

fn state(agent: &Subagent) -> RowStatus {
    match agent.end {
        None => RowStatus::Pending,
        Some(SubagentEnd::Completed) => RowStatus::Ok,
        Some(SubagentEnd::Failed | SubagentEnd::Stopped) => RowStatus::Error,
    }
}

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
    let done = agent.steps_before_report();
    let skipped = done.len().saturating_sub(STEPS);
    let steps: Vec<String> = done[skipped..]
        .iter()
        .map(|step| step_line(step, agents, root))
        .collect();
    if !steps.is_empty() {
        lines.push(String::new());
        lines.push(if skipped > 0 {
            format!("Steps (the last {STEPS} of {}):", done.len())
        } else {
            "Steps:".to_owned()
        });
        lines.extend(steps);
    }
    (title, lines.join("\n"), state(agent))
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
