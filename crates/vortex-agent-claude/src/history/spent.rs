//! What a stored conversation spent, which a reopened chat shows until the
//! CLI, which goes on counting from there, reports with the next turn.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use vortex_agent::SpentTokens;

use crate::wire::PromptUsage;

#[derive(Deserialize)]
struct Stored {
    message: Option<StoredMessage>,
}

#[derive(Deserialize)]
struct StoredMessage {
    id: Option<String>,
    usage: Option<StoredUsage>,
}

#[derive(Deserialize)]
struct StoredUsage {
    #[serde(flatten)]
    prompt: PromptUsage,
    #[serde(default)]
    output_tokens: u64,
}

/// The tokens of conversation `id` and of the subagents it ran.
pub fn spent(dirs: &[PathBuf], id: &str) -> Option<SpentTokens> {
    let (dir, text) = super::stored(dirs, id).ok()?;
    let mut total = requests(&text);
    for agent in agents(&dir.join(id).join("subagents")) {
        total += requests(&agent);
    }
    (total.total() > 0).then_some(total)
}

fn agents(dir: &Path) -> Vec<String> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    files
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|it| it == "jsonl"))
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect()
}

/// A reply is stored as a line for each of its parts, each with the usage of
/// the whole as it was then: the last one counts.
fn requests(text: &str) -> SpentTokens {
    let mut requests: HashMap<String, StoredUsage> = HashMap::new();
    for line in text.lines().filter(|line| line.contains("\"usage\"")) {
        let stored = serde_json::from_str::<Stored>(line).ok();
        let message = stored.and_then(|stored| stored.message);
        if let Some(StoredMessage {
            id: Some(id),
            usage: Some(usage),
        }) = message
        {
            requests.insert(id, usage);
        }
    }
    let mut total = SpentTokens::default();
    for usage in requests.values() {
        total += SpentTokens {
            input: usage.prompt.input_tokens,
            cached: usage.prompt.cache_read_input_tokens,
            written: usage.prompt.cache_creation_input_tokens,
            output: usage.output_tokens,
        };
    }
    total
}

#[cfg(test)]
mod tests {
    use super::requests;

    #[test]
    fn a_reply_stored_in_parts_counts_once() {
        let line = |id: &str, output: u64| {
            serde_json::json!({
                "type": "assistant",
                "message": {
                    "id": id,
                    "usage": { "input_tokens": 2, "cache_read_input_tokens": 100, "output_tokens": output },
                },
            })
            .to_string()
        };
        let text = [line("a", 1), line("a", 7), line("b", 3)].join("\n");
        let spent = requests(&text);
        assert_eq!((spent.input, spent.cached, spent.output), (4, 200, 10));
    }
}
