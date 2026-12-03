//! What a tool row shows under its header: a file edit's lines, a
//! terminal's command and output, or the one line that sums a result up.

use gpui_kit::{AnyElement, App};
use vortex_agent::ToolCall;

use super::{EntryContext, sub_line};
use crate::{
    code_block::{self, CodeLine, LineKind},
    tool_format::{self, EditDiff},
    transcript::ToolResult,
};

pub(super) fn render(
    call: &ToolCall,
    result: Option<&ToolResult>,
    context: &EntryContext,
    cx: &App,
) -> Vec<AnyElement> {
    if let Some(diff) = tool_format::edit_diff(&call.name, &call.input) {
        return edit(&diff, result, context, cx);
    }
    // The header holds a command's first line cut short; opened, the row
    // shows it whole, as typed, above what it printed.
    let mut lines = command_lines(call, context);
    let mut body = Vec::new();
    if let Some(result) = result {
        let shown = (tool_format::shows_output(&call.name) || context.toggled)
            && !result.output.trim().is_empty();
        if shown {
            lines.extend(
                result
                    .output
                    .lines()
                    .map(|line| CodeLine::new(line, LineKind::Plain)),
            );
        } else {
            body.push(sub_line(
                &tool_format::summary(&call.name, &result.output),
                result.is_error,
                cx,
            ));
        }
    }
    if !lines.is_empty() {
        body.insert(0, code_block::render(context.id, &lines, false, cx));
    }
    body
}

fn edit(
    diff: &EditDiff,
    result: Option<&ToolResult>,
    context: &EntryContext,
    cx: &App,
) -> Vec<AnyElement> {
    let error = result.filter(|result| result.is_error);
    let summary = error.map_or_else(|| diff.summary(), |result| result.output.clone());
    // Once the tool ran, its patch shows where in the file the lines
    // changed, around the lines left as they were.
    let patch = result.map_or(&[][..], |result| result.patch.as_slice());
    let (lines, numbered) = if patch.is_empty() {
        (diff_lines(diff), diff.whole_file)
    } else {
        (code_block::patch_lines(patch), false)
    };
    vec![
        sub_line(&summary, error.is_some(), cx),
        code_block::render(context.id, &lines, numbered, cx),
    ]
}

/// A terminal's command, every line of it, once its row is opened: `$` on
/// the first line and the rest indented under it.
fn command_lines(call: &ToolCall, context: &EntryContext) -> Vec<CodeLine> {
    if !context.toggled || !tool_format::shows_output(&call.name) {
        return Vec::new();
    }
    let command = call
        .input
        .get("command")
        .and_then(serde_json::Value::as_str);
    command
        .unwrap_or_default()
        .lines()
        .enumerate()
        .map(|(index, line)| {
            let lead = if index == 0 { "$ " } else { "  " };
            CodeLine::new(format!("{lead}{line}"), LineKind::Plain)
        })
        .collect()
}

fn diff_lines(diff: &EditDiff) -> Vec<CodeLine> {
    let removed = diff
        .removed
        .iter()
        .map(|line| CodeLine::new(line.as_str(), LineKind::Removed));
    let added = diff
        .added
        .iter()
        .map(|line| CodeLine::new(line.as_str(), LineKind::Added));
    removed.chain(added).collect()
}
