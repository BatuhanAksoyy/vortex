//! Looking through what was said in the stored conversations.

use std::{
    fs::File,
    io::{BufRead as _, BufReader},
    path::{Path, PathBuf},
    task::Poll,
};

use serde_json::Value;
use vortex_agent::{FoundSession, snippet};

use super::messages;

/// The conversations in `dirs` in which the user or the agent said `words`.
pub async fn search(dirs: &[PathBuf], words: &str) -> Vec<FoundSession> {
    let mut files = Vec::new();
    for dir in dirs {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        files.extend(entries.map(|entry| entry.path()));
    }
    let mut found = Vec::new();
    for file in files {
        found.extend(look_in(&file, words));
        // A search no longer wanted is dropped here, between files.
        give_way().await;
    }
    found
}

fn look_in(path: &Path, words: &str) -> Option<FoundSession> {
    let id = path.file_name()?.to_str()?.strip_suffix(".jsonl")?;
    let lines = BufReader::new(File::open(path).ok()?).lines();
    let first = as_stored(words.split_whitespace().next()?);
    let snippet = lines
        .map_while(Result::ok)
        // Most lines are tools' outputs, which are long to parse.
        .filter(|line| line.to_lowercase().contains(&first))
        .filter_map(|line| messages::said(&serde_json::from_str::<Value>(&line).ok()?))
        .find_map(|said| snippet(&said, words))?;
    Some(FoundSession {
        id: id.to_owned(),
        snippet,
    })
}

/// `word` as it stands in a stored line, which is JSON: a quote and a
/// backslash have a backslash before them there.
fn as_stored(word: &str) -> String {
    let quoted = Value::from(word.to_lowercase()).to_string();
    quoted[1..quoted.len() - 1].to_owned()
}

async fn give_way() {
    let mut given = false;
    std::future::poll_fn(|cx| {
        if given {
            return Poll::Ready(());
        }
        given = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_is_found_by_what_either_side_said() {
        let dir = tempfile::tempdir().unwrap();
        for (name, fixture) in [
            (
                "asked",
                include_str!("../../tests/fixtures/followup-session.jsonl"),
            ),
            (
                "other",
                include_str!("../../tests/fixtures/edit-session.jsonl"),
            ),
        ] {
            std::fs::write(dir.path().join(format!("{name}.jsonl")), fixture).unwrap();
        }
        let dirs = [dir.path().to_owned(), dir.path().join("gone")];
        let search = |words| futures::executor::block_on(search(&dirs, words));
        let ids = |words| -> Vec<String> { search(words).into_iter().map(|it| it.id).collect() };
        assert_eq!(ids("LANTERN"), ["asked"]);
        assert_eq!(ids("tool_use_id"), [""; 0], "only what was said");
        let line =
            r#"{"type":"user","uuid":"u","message":{"content":"in \"Quotes\" at C:\\temp"}}"#;
        std::fs::write(dir.path().join("quoted.jsonl"), line).unwrap();
        assert_eq!(ids("\"quotes\""), ["quoted"]);
        assert_eq!(ids(r"c:\temp"), ["quoted"]);
        assert_eq!(
            super::super::files(&dirs, "asked"),
            [dir.path().join("asked.jsonl")]
        );
    }
}
