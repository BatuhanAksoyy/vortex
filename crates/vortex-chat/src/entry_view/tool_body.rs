//! What a tool row shows under its header: a file edit's lines, a
//! terminal's command and output, or the one line that sums a result up.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, TestSupportExt,
    component::{text::TextView, tooltip::Tooltip},
    div,
};
use vortex_agent::ToolCall;

use super::{EntryContext, links, show_more, sub_line};
use crate::{
    chat_view::ChatEvent,
    code_block::{self, CodeLine, Keep, Part},
    decided,
    edit_diff::{self, EditDiff, LineKind, Tense},
    tool_format::{self, Screen},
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
        let shown = code_block::whole(&given, Keep::Start);
        body.push(code_block::render(
            context.id,
            part,
            (&given, shown),
            false,
            cx,
        ));
    }
    let Some(result) = result else {
        body.extend(so_far(call, context, cx));
        return body;
    };
    if let Some(screen) = tool_format::terminal_screen(&call.name, &result.output) {
        body.push(terminal_line(&screen, result.is_error, context, cx));
        body.extend(printed(screen.text, result.is_error, context, cx));
        return body;
    }
    let shown = (tool_format::shows_output(&call.name) || context.toggled)
        && !result.output.trim().is_empty();
    if shown {
        body.extend(printed(&result.output, result.is_error, context, cx));
    } else {
        body.push(sub_line(
            &tool_format::outcome(&call.name, &result.output, result.is_error),
            result.is_error,
            cx,
        ));
    }
    body
}

/// Says which terminal the screen is of, and goes to it when clicked.
fn terminal_line(screen: &Screen, is_error: bool, context: &EntryContext, cx: &App) -> AnyElement {
    let line = sub_line(screen.heading, is_error, cx);
    let Some(number) = screen.terminal() else {
        return line;
    };
    let view = context.view.clone();
    div()
        .id(("tool-terminal", context.id))
        .test_support()
        .cursor_pointer()
        .hover(gpui_kit::Styled::underline)
        .tooltip(move |window, cx| {
            Tooltip::new(format!("Show Terminal {number}")).build(window, cx)
        })
        .on_click(move |_, _, cx| {
            // The row's own click expands it.
            cx.stop_propagation();
            let _ = view.update(cx, |_, cx| cx.emit(ChatEvent::ShowTerminal(number)));
        })
        .child(line)
        .into_any_element()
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
        .chain(output_box(&shown.join("\n"), Keep::End, context, cx))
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
        return Some(
            output_box(&readable, Keep::Start, context, cx)
                .into_iter()
                .collect(),
        );
    }
    let line =
        |(question, answer): (String, String)| sub_line(&format!("{question} {answer}"), false, cx);
    Some(answers.into_iter().map(line).collect())
}

/// What a tool printed: a few lines until opened, the last ones when it
/// failed, as they say why.
fn printed(text: &str, failed: bool, context: &EntryContext, cx: &App) -> Vec<AnyElement> {
    let lines = plain_lines(text);
    let keep = if failed { Keep::End } else { Keep::Start };
    let cut = code_block::preview(&lines, context.columns, keep).len() < lines.len();
    let more = cut.then(|| show_more(lines.len(), context, cx).into_any_element());
    output_box(text, keep, context, cx)
        .into_iter()
        .chain(more)
        .collect()
}

fn plain_lines(text: &str) -> Vec<CodeLine> {
    let lines = text.lines();
    lines
        .map(|line| CodeLine::new(line, LineKind::Plain))
        .collect()
}

/// `text` in a box of its own; none when there is none.
pub(super) fn output_box(
    text: &str,
    keep: Keep,
    context: &EntryContext,
    cx: &App,
) -> Option<AnyElement> {
    if text.trim().is_empty() {
        return None;
    }
    let lines = plain_lines(text);
    let shown = if context.toggled {
        code_block::whole(&lines, keep)
    } else {
        code_block::preview(&lines, context.columns, keep)
    };
    Some(code_block::render(
        context.id,
        Part::Output,
        (&lines, shown),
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
    let short = code_block::preview(&lines, context.columns, Keep::Changes);
    let cut = short.len() < lines.len();
    let shown = if context.toggled {
        code_block::whole(&lines, Keep::Start)
    } else {
        short
    };
    let more = cut.then(|| show_more(lines.len(), context, cx));
    let box_ = code_block::render(context.id, Part::Output, (&lines, shown), numbered, cx);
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
