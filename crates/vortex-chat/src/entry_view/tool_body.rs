//! What a tool row shows under its header: a file edit's lines, a
//! terminal's command and output, or the one line that sums a result up.

use gpui_kit::{AnyElement, App};
use vortex_agent::ToolCall;

use super::{EntryContext, sub_line};
use crate::{
    code_block::{self, CodeLine, LineKind, Part},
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
    let mut body = Vec::new();
    // The header holds a command's first line cut short; opened, the row
    // shows it whole in a box of its own above what it printed.
    let command = command_lines(call, context);
    if !command.is_empty() {
        body.push(code_block::render(
            context.id,
            Part::Command,
            &command,
            false,
            cx,
        ));
    }
    let Some(result) = result else { return body };
    if let Some(screen) = tool_format::terminal_screen(&call.name, &result.output) {
        body.push(sub_line(screen.heading, result.is_error, cx));
        body.extend(output_box(screen.text, context, cx));
        return body;
    }
    let shown = (tool_format::shows_output(&call.name) || context.toggled)
        && !result.output.trim().is_empty();
    if shown {
        body.extend(output_box(&result.output, context, cx));
    } else {
        body.push(sub_line(
            &tool_format::summary(&call.name, &result.output),
            result.is_error,
            cx,
        ));
    }
    body
}

/// What a command printed, in a box of its own; none when it printed nothing.
fn output_box(text: &str, context: &EntryContext, cx: &App) -> Option<AnyElement> {
    if text.trim().is_empty() {
        return None;
    }
    let lines: Vec<_> = (text.lines())
        .map(|line| CodeLine::new(line, LineKind::Plain))
        .collect();
    Some(code_block::render(
        context.id,
        Part::Output,
        &lines,
        false,
        cx,
    ))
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
        code_block::render(context.id, Part::Output, &lines, numbered, cx),
    ]
}

/// A terminal's command, every line of it, once its row is opened.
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
        .map(|line| CodeLine::new(line, LineKind::Plain))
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
