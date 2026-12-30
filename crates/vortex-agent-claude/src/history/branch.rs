//! The lines of a stored conversation that belong to it.
//!
//! The lines form a tree: each names its parent, and editing an earlier
//! message starts a new branch in the same file. The conversation is the
//! branch that ends at the last message, walked back to its start.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::{messages::field, parallel};

/// The branch ending at the last message, oldest first. A compaction starts
/// a new chain whose first line still names the one before it.
pub(super) fn last(lines: &[Value]) -> Vec<&Value> {
    let by_id: HashMap<&str, usize> = (0..)
        .zip(lines)
        .filter_map(|(at, line)| Some((field(line, "uuid")?, at)))
        .collect();
    let mut next = lines.iter().rposition(ends_chain);
    let mut seen = HashSet::new();
    let mut chain = Vec::new();
    while let Some(at) = next.filter(|at| seen.insert(*at)) {
        chain.push(at);
        let line = &lines[at];
        let parent = field(line, "parentUuid").or_else(|| field(line, "logicalParentUuid"));
        next = parent.and_then(|parent| by_id.get(parent).copied());
    }
    let places = parallel::with_them(lines, &chain);
    places.into_iter().map(|at| &lines[at]).collect()
}

/// A message, one that reached the model during a turn, or a note the CLI
/// adds after the last one.
fn ends_chain(line: &Value) -> bool {
    let is_queued = || line.pointer("/attachment/type") == Some(&Value::from("queued_command"));
    is_main_message(line) || is_queued() || super::notes::is_note(line)
}

fn is_main_message(line: &Value) -> bool {
    matches!(field(line, "type"), Some("user" | "assistant"))
        && line.get("isSidechain") != Some(&Value::Bool(true))
}
