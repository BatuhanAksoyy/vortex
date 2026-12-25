//! What the agent did in the browser beside the chat, in words. Its calls
//! name elements by a number, so what they were called comes from the
//! answer.

use serde_json::Value;

use crate::tool_format::mcp_name;

/// What a row calls every one of them.
pub const TITLE: &str = "Browser";
/// Longer texts are cut in the line.
const MAX_WORDS: usize = 80;

/// The browser tool `tool` is, by what comes after `browser_`.
pub fn browser_tool(tool: &str) -> Option<&str> {
    let (server, name) = mcp_name(tool)?;
    name.strip_prefix("browser_").filter(|_| server == "vortex")
}

/// What a call to `tool` did, or is about to do while there is no `output`
/// yet: "Clicked “Save”". `None` for a tool that is not the browser's.
pub fn said(tool: &str, input: &Value, output: Option<&str>) -> Option<String> {
    let tool = browser_tool(tool)?;
    let given = |key: &str| short(input[key].as_str().unwrap_or_default());
    Some(match tool {
        "navigate" if input["url"].is_string() => {
            let url = given("url");
            let done = output.map_or("Open", |_| "Opened");
            format!("{done} {}", url.split("://").nth(1).unwrap_or(&url))
        }
        "type" => typed(&given("text"), output),
        "console" | "network" => read(tool, output),
        "evaluate" => format!("Ran {}", given("expression")),
        "tabs" => tabs(input, output),
        _ => match always(tool) {
            Some(words) => words.to_owned(),
            None => output.map_or_else(|| planned(tool, input), first_sentence),
        },
    })
}

/// The tools whose line is the same whatever they were given.
fn always(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "snapshot" => "Read the page",
        "questions" => "Read what the page asks",
        "answer" => "Answered the page",
        "screenshot" => "Took a picture of the page",
        _ => return None,
    })
}

/// What an action's answer adds to the line [`said`] makes of it.
pub fn summary(tool: &str, output: &str) -> Option<String> {
    Some(match browser_tool(tool)? {
        "console" => {
            let line = output.lines().find(|line| line.starts_with("[error]"));
            line.or(output.lines().nth(1)).unwrap_or(output).to_owned()
        }
        "network" => {
            let failed = |line: &&str| {
                let status = line.split(' ').nth(2).unwrap_or_default();
                status == "failed" || status.starts_with(['4', '5'])
            };
            let line = output.lines().skip(1).find(failed);
            line.or(output.lines().nth(1)).unwrap_or(output).to_owned()
        }
        "snapshot" | "navigate" => output.lines().next().unwrap_or_default().to_owned(),
        "click" | "type" | "press_key" | "choose" | "view" => {
            let (_, rest) = output.split_once(". ")?;
            rest.lines().next().unwrap_or_default().to_owned()
        }
        _ => return None,
    })
}

fn typed(text: &str, output: Option<&str>) -> String {
    let Some(output) = output else {
        return format!("Type “{text}”");
    };
    let done = first_sentence(output);
    match done.strip_prefix("Typed in ") {
        Some(field) => format!("Typed “{text}” in {field}"),
        None => format!("Typed “{text}”"),
    }
}

/// The count the answer begins with: "1 error in 4 lines".
fn read(tool: &str, output: Option<&str>) -> String {
    let what = if tool == "console" {
        "console"
    } else {
        "requests"
    };
    let first = output.and_then(|output| output.lines().next());
    let count = first.and_then(|line| line.strip_suffix(':'));
    match count {
        Some(count) => format!("Read the {what}: {count}"),
        None => format!("Read the {what}"),
    }
}

fn tabs(input: &Value, output: Option<&str>) -> String {
    let tab = input["tab"].as_u64();
    let label = tab.and_then(|tab| {
        let start = format!("{tab}: ");
        let line = output?.lines().find_map(|line| line.strip_prefix(&start))?;
        Some(line.split(" (").next().unwrap_or(line).to_owned())
    });
    let tab = tab.map_or_else(String::new, |tab| format!(" {tab}"));
    let of = label.map_or_else(String::new, |label| format!(", {label}"));
    match input["action"].as_str() {
        Some("open") => match input["url"].as_str() {
            Some(url) => format!("Opened a tab, {}", short(url)),
            None => "Opened a tab".to_owned(),
        },
        Some("select") => format!("Switched to tab{tab}{of}"),
        Some("close") => format!("Closed tab{tab}"),
        _ => "Listed the tabs".to_owned(),
    }
}

/// What a call does that has not been answered, or was refused.
fn planned(tool: &str, input: &Value) -> String {
    let given = |key: &str| short(input[key].as_str().unwrap_or_default());
    match tool {
        "click" => "Click".to_owned(),
        "press_key" => format!("Press {}", given("key")),
        "choose" if input["option"].is_string() => format!("Choose “{}”", given("option")),
        "choose" => "Give the page files".to_owned(),
        "view" => "Change the page's size".to_owned(),
        "navigate" => format!("Go {}", given("go")),
        other => other.replace('_', " "),
    }
}

/// An answer's first sentence, which says what was done, without its stop.
fn first_sentence(output: &str) -> String {
    let line = output.lines().next().unwrap_or_default();
    let sentence = line.split(". ").next().unwrap_or(line);
    short(sentence.trim_end_matches('.'))
}

fn short(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    match line.char_indices().nth(MAX_WORDS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn line(tool: &str, input: &Value, output: &str) -> String {
        said(&format!("mcp__vortex__browser_{tool}"), input, Some(output)).unwrap()
    }

    #[test]
    fn a_step_says_what_was_done_to_what() {
        let at = "The page is at http://localhost:5173/ (Notes).";
        let click = format!("Clicked “New note”. {at}");
        assert_eq!(
            line("click", &json!({"ref": 4}), &click),
            "Clicked “New note”"
        );
        assert_eq!(
            summary("mcp__vortex__browser_click", &click).as_deref(),
            Some(at)
        );
        let typed = format!("Typed in “Search notes”. {at}");
        let input = json!({"ref": 4, "text": "river birds"});
        assert_eq!(
            line("type", &input, &typed),
            "Typed “river birds” in “Search notes”"
        );
        let input = json!({"url": "http://localhost:5173/"});
        assert_eq!(line("navigate", &input, at), "Opened localhost:5173/");
    }

    #[test]
    fn the_consoles_first_error_is_told() {
        let output = "1 error in 2 lines:\n[info] connected.\n[error] Failed to load /api";
        assert_eq!(
            line("console", &json!({}), output),
            "Read the console: 1 error in 2 lines"
        );
        let summary = |tool: &str, output| summary(&format!("mcp__vortex__browser_{tool}"), output);
        assert_eq!(
            summary("console", output).as_deref(),
            Some("[error] Failed to load /api")
        );
        let output = "2 requests, 1 failed:\n1. GET 200 3 ms http://a/\n2. GET 500 9 ms http://a/b";
        assert_eq!(
            summary("network", output).as_deref(),
            Some("2. GET 500 9 ms http://a/b")
        );
    }

    #[test]
    fn a_tab_is_named_and_what_is_not_done_yet_is_said_so() {
        let list = "1: localhost:5173 (yours)\n2: New Tab (open)\n(Written by the page)";
        let input = json!({"action": "select", "tab": 1});
        assert_eq!(
            line("tabs", &input, list),
            "Switched to tab 1, localhost:5173"
        );
        let waiting =
            |tool: &str, input| said(&format!("mcp__vortex__browser_{tool}"), &input, None);
        assert_eq!(
            waiting("click", json!({"ref": 1})).as_deref(),
            Some("Click")
        );
        assert_eq!(
            waiting("press_key", json!({"key": "enter"})).as_deref(),
            Some("Press enter")
        );
        assert_eq!(said("Bash", &json!({}), None), None);
        assert_eq!(said("mcp__other__browser_click", &json!({}), None), None);
    }
}
