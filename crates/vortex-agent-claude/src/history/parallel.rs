//! Tools the model calls together are stored one to a line, each call the
//! parent of the next, and each result the child of its call. What was said
//! next follows the result stored last, so the way back from the end of the
//! conversation passes by the other results, and by the calls after the one
//! it comes to.

use std::collections::{BTreeSet, HashSet};

use serde_json::Value;

use super::messages::field;

/// The places in `lines` of the branch at `chain`, with the calls and results
/// it passes by, in the order they were stored.
pub fn with_them(lines: &[Value], chain: &[usize]) -> Vec<usize> {
    let kept: BTreeSet<usize> = chain.iter().copied().collect();
    let of_chain = chain.iter().filter_map(|&at| model_message(&lines[at]));
    let said: HashSet<&str> = of_chain.collect();
    let is_call = |line: &Value| model_message(line).is_some_and(|message| said.contains(message));
    let calls = lines.iter().filter(|line| is_call(line));
    let calls: HashSet<&str> = calls.filter_map(|line| field(line, "uuid")).collect();
    let is_result = |line: &Value| {
        holds_result(line) && field(line, "parentUuid").is_some_and(|call| calls.contains(call))
    };
    // A line is stored after the ones it follows, so the places tell the
    // chain's own order too.
    let passed = lines.iter().enumerate();
    let passed = passed.filter(|(_, line)| is_call(line) || is_result(line));
    let all: BTreeSet<usize> = passed.map(|(at, _)| at).chain(kept).collect();
    all.into_iter().collect()
}

/// The model's message a line is a block of.
fn model_message(line: &Value) -> Option<&str> {
    if field(line, "type") != Some("assistant") {
        return None;
    }
    field(line.get("message")?, "id")
}

fn holds_result(line: &Value) -> bool {
    let content = line.pointer("/message/content").and_then(Value::as_array);
    content.is_some_and(|blocks| {
        blocks
            .iter()
            .any(|block| field(block, "type") == Some("tool_result"))
    })
}

#[cfg(test)]
mod tests {
    use vortex_agent::{AgentEvent, PastMessage};

    use crate::history::messages::messages;

    /// Three files read in one reply (capture.py parallel); the first was
    /// done last.
    const STORED: &str = include_str!("../../tests/fixtures/parallel-session.jsonl");

    #[test]
    fn tools_called_together_all_show_with_their_results() {
        let shown = messages(STORED);
        let (mut calls, mut results) = (Vec::new(), Vec::new());
        for message in &shown {
            match message {
                PastMessage::Agent(AgentEvent::ToolCall(call)) => calls.push(call.id.as_str()),
                PastMessage::Agent(AgentEvent::ToolResult { id, .. }) => results.push(id.as_str()),
                _ => {}
            }
        }
        assert_eq!(calls, ["toolu_02", "toolu_03", "toolu_04"]);
        assert_eq!(results, ["toolu_03", "toolu_04", "toolu_02"]);
        let last = shown.last();
        assert!(
            matches!(last, Some(PastMessage::Agent(AgentEvent::TextDelta { text, .. })) if text == "A lantern each."),
            "{last:?}"
        );
    }
}
