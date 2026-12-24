//! What a tool row shows under its header: a file edit's lines, a
//! terminal's command and output, or the one line that sums a result up.

use gpui_kit::{AnyElement, App, IntoElement, component::text::TextView};
use vortex_agent::ToolCall;

use super::{EntryContext, links, show_more, sub_line};
use crate::{
    code_block::{self, CodeLine, Part, ROWS_IN_VIEW},
    decided,
    edit_diff::{self, EditDiff, LineKind, Tense},
    tool_format,
    transcript::ToolResult,
};

pub(super) fn render(
    call: &ToolCall,
    result: Option<&ToolResult>,
    context: &EntryContext,
    cx: &App,
) -> Vec<AnyElement> {
    if edit_diff::is_edit(&call.name) {
        return edit(call, result, context, cx);
    }
    if let Some(body) = result.and_then(|result| decision(call, result, context, cx)) {
        return body;
    }
    let mut body = Vec::new();
    // The header holds a command's first line cut short; opened, the row
    // shows it whole in a box of its own above what it printed.
    let command = command_lines(call, context);
    let (part, given) = if command.is_empty() {
        (Part::Given, given_lines(call, context))
    } else {
        (Part::Command, command)
    };
    if !given.is_empty() {
        body.push(code_block::render(context.id, part, &given, false, cx));
    }
    let Some(result) = result else {
        body.extend(so_far(call, context, cx));
        return body;
    };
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

/// Lines of a running command shown until it is done; all, once opened.
const LATEST_LINES: usize = 5;

/// How long a command has been running, and the last of what it printed.
fn so_far(call: &ToolCall, context: &EntryContext, cx: &App) -> Vec<AnyElement> {
    if !tool_format::shows_output(&call.name) {
        return Vec::new();
    }
    let began = context.times.map(|times| times.began);
    let runs = began.and_then(|began| began.elapsed().ok());
    let said = match runs.unwrap_or_default() {
        // Tenths would only flicker.
        runs if runs.as_secs() < 10 => format!("Running · {}s", runs.as_secs()),
        runs => format!("Running · {}", crate::clock::took(runs)),
    };
    let lines: Vec<&str> = context.printed.trim_end().lines().collect();
    let shown = if context.toggled {
        &lines[..]
    } else {
        &lines[lines.len().saturating_sub(LATEST_LINES)..]
    };
    [sub_line(&said, false, cx)]
        .into_iter()
        .chain(output_box(&shown.join("\n"), context, cx))
        .collect()
}

/// What the user answered, or the plan they approved, shown once opened.
fn decision(
    call: &ToolCall,
    result: &ToolResult,
    context: &EntryContext,
    cx: &App,
) -> Option<Vec<AnyElement>> {
    if let Some(plan) = decided::approved_plan(call, &result.output) {
        let opened = context.toggled.then(|| {
            let plan = TextView::markdown(("plan", context.id), plan.to_owned());
            links::handle(plan, context.view)
                .selectable(true)
                .into_any_element()
        });
        let said = sub_line("Approved", false, cx);
        return Some([said].into_iter().chain(opened).collect());
    }
    let answers = decided::answers(call, &result.output)?;
    if context.toggled {
        let readable = decided::readable(call, &result.output)?;
        return Some(output_box(&readable, context, cx).into_iter().collect());
    }
    let line =
        |(question, answer): (String, String)| sub_line(&format!("{question} {answer}"), false, cx);
    Some(answers.into_iter().map(line).collect())
}

/// What a command printed, in a box of its own; none when it printed nothing.
pub(super) fn output_box(text: &str, context: &EntryContext, cx: &App) -> Option<AnyElement> {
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
    call: &ToolCall,
    result: Option<&ToolResult>,
    context: &EntryContext,
    cx: &App,
) -> Vec<AnyElement> {
    let error = result.filter(|result| result.is_error);
    // Once the tool ran, its patch shows where in the file the lines
    // changed, around the lines left as they were.
    let patch = result.map_or(&[][..], |result| result.patch.as_slice());
    let (lines, numbered, summary) = if patch.is_empty() {
        let diff = EditDiff::of(&call.name, &call.input).unwrap_or_default();
        let lines = code_block::edit_lines(&diff);
        // Refused, stopped or still asked about, nothing was done yet.
        let tense = result.map_or(Tense::ToDo, |_| Tense::Done);
        (lines, diff.numbered(), diff.summary(tense))
    } else {
        let lines = code_block::patch_lines(patch);
        (lines, false, edit_diff::patch_summary(patch))
    };
    let summary = error.map_or(summary, |result| result.output.clone());
    if context.on_card && !context.toggled {
        return vec![sub_line(&summary, false, cx)];
    }
    let part = if context.toggled {
        Part::WholeOutput
    } else {
        Part::Output
    };
    let more = (lines.len() > ROWS_IN_VIEW).then(|| show_more(lines.len(), context, cx));
    let box_ = code_block::render(context.id, part, &lines, numbered, cx);
    [sub_line(&summary, error.is_some(), cx), box_]
        .into_iter()
        .chain(more.map(IntoElement::into_any_element))
        .collect()
}

/// All a connected app's tool was given, once its row is opened: the header
/// tells one of the arguments.
fn given_lines(call: &ToolCall, context: &EntryContext) -> Vec<CodeLine> {
    if !context.toggled || tool_format::mcp_name(&call.name).is_none() {
        return Vec::new();
    }
    let given = tool_format::arguments(&call.input);
    let lines = given.lines();
    lines
        .map(|line| CodeLine::new(line, LineKind::Plain))
        .collect()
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
