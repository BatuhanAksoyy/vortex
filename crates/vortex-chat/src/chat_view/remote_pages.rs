//! A subagent's whole account as a phone reads it on a page of its own:
//! what it was asked, everything it said and did, and its report. The rows
//! carry only a cut-down version, as they are sent with every change.

use std::fmt::Write as _;

use super::ChatView;
use crate::{
    subagent_view, tool_format,
    transcript::{Step, Subagents, ToolResult},
};

/// How much of one tool's result a page keeps.
const RESULT_CHARS: usize = 1_500;

impl ChatView {
    /// The title and text of the page for subagent `id`, the entry id of its
    /// row, or `None` when there is no such subagent.
    #[must_use]
    pub fn remote_subagent_page(&self, id: u64) -> Option<(String, String)> {
        let agents = self.transcript.subagents();
        let agent = agents.get(id)?;
        let title = if agent.description.is_empty() {
            "Agent".to_owned()
        } else {
            agent.description.clone()
        };
        let mut text = subagent_view::full_status(agent, agents);
        if let Some(identity) = subagent_view::identity(agent) {
            let _ = write!(text, "\n{identity}");
        }
        if let Some(prompt) = agent.call.input.get("prompt").and_then(|p| p.as_str()) {
            let _ = write!(text, "\n\nAsked:\n{}", prompt.trim());
        }
        for (at, step) in agent.steps.iter().enumerate() {
            let _ = write!(text, "\n\n{}. {}", at + 1, self.step_text(step, agents));
        }
        let report = agent
            .summary
            .clone()
            .or_else(|| agent.result.as_ref().map(|result| result.output.clone()))
            .filter(|report| !report.trim().is_empty());
        if let Some(report) = report {
            let _ = write!(text, "\n\nReport:\n{}", report.trim());
        }
        Some((title, text))
    }
}

impl ChatView {
    /// One step as the page words it: what was done, then what came of it.
    fn step_text(&self, step: &Step, agents: &Subagents) -> String {
        match step {
            Step::Tool { call, result } => {
                let what = tool_format::detail(&call.input, &self.cwd);
                let mut text = format!("{} {}", tool_format::title(&call.name), what.trim());
                if let Some(result) = result.as_ref().filter(|r| !r.output.is_empty()) {
                    text.push('\n');
                    text.push_str(&result_text(result));
                }
                text
            }
            Step::Text(said) => format!("Said:\n{}", said.trim()),
            Step::Message(sent) => format!("Message sent to it:\n{}", sent.trim()),
            Step::Subagent(inner) => {
                let name = agents.get(*inner).map_or("", |a| a.description.as_str());
                format!("Started an agent: {name}")
            }
        }
    }
}

/// What a tool came back with, labelled, and cut short.
fn result_text(result: &ToolResult) -> String {
    let label = if result.is_error { "Error" } else { "Result" };
    let shown: String = result.output.chars().take(RESULT_CHARS).collect();
    let more = if shown.len() < result.output.len() {
        "…"
    } else {
        ""
    };
    format!("{label}:\n{shown}{more}")
}
