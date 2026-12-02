//! What goes to the phone about a transcript: only what changed since the
//! phone last heard, in pieces the relay lets through.

use std::collections::HashMap;

use crate::{Entry, ToPhone};

/// An entry's text is cut here; the phone is for following along, and the
/// whole text is in Vortex.
pub const MAX_TEXT: usize = 8 * 1024;
/// A tool call's detail is cut shorter: it is for a look, in a sheet.
pub const MAX_DETAIL: usize = 4 * 1024;
/// A message holds entries up to this many bytes of JSON, well under the
/// relay's frame limit.
const PIECE: usize = 96 * 1024;
/// The phone keeps this many rows, so sending more is waste.
pub const MAX_ROWS: usize = 500;
const CUT: &str = "…";

/// What the phone has been sent of one session's transcript.
#[derive(Default)]
pub struct Sent {
    entries: HashMap<u64, Entry>,
}

impl Sent {
    /// Forgets what was sent, as for a phone that just came: the next
    /// [`Sent::changes`] is the whole transcript.
    pub fn reset(&mut self) {
        self.entries.clear();
    }

    /// The messages that bring the phone up to date with `entries`; none
    /// when it is. The whole transcript is sent again if an entry it has was
    /// taken away from the transcript. One that only fell out of the last
    /// [`MAX_ROWS`] is not: the phone keeps as many and drops the oldest
    /// itself, and a long chat would otherwise be sent whole with every row.
    pub fn changes(&mut self, session: &str, entries: &[Entry]) -> Vec<ToPhone> {
        let ids: std::collections::HashSet<u64> = entries.iter().map(|entry| entry.id).collect();
        let from = entries.len().saturating_sub(MAX_ROWS);
        let entries: Vec<Entry> = entries[from..].iter().map(cut).collect();
        if self.entries.keys().any(|id| !ids.contains(id)) {
            self.reset();
        }
        let shown: std::collections::HashSet<u64> = entries.iter().map(|entry| entry.id).collect();
        self.entries.retain(|id, _| shown.contains(id));
        let replace = self.entries.is_empty();
        let changed: Vec<Entry> = entries
            .into_iter()
            .filter(|entry| self.entries.get(&entry.id) != Some(entry))
            .collect();
        if changed.is_empty() && !replace {
            return Vec::new();
        }
        for entry in &changed {
            self.entries.insert(entry.id, entry.clone());
        }
        pieces(session, changed, replace)
    }
}

fn cut(entry: &Entry) -> Entry {
    let mut entry = entry.clone();
    shorten(&mut entry.text, MAX_TEXT);
    shorten(&mut entry.detail, MAX_DETAIL);
    entry
}

/// Cuts `text` to at most `most` bytes, on a character, and marks the cut.
fn shorten(text: &mut String, most: usize) {
    if text.len() > most {
        let mut end = most;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str(CUT);
    }
}

/// What an entry takes in a message: its JSON, which escaping can make
/// several times its text.
fn weight(entry: &Entry) -> usize {
    serde_json::to_vec(entry).map_or(entry.text.len() * 6, |json| json.len() + 1)
}

/// `entries` in messages of at most [`PIECE`] bytes; the first replaces the
/// phone's copy when `replace`.
fn pieces(session: &str, entries: Vec<Entry>, replace: bool) -> Vec<ToPhone> {
    let mut messages = Vec::new();
    let mut piece = Vec::new();
    let mut size = 0;
    for entry in entries {
        let weight = weight(&entry);
        if size + weight > PIECE && !piece.is_empty() {
            messages.push(std::mem::take(&mut piece));
            size = 0;
        }
        size += weight;
        piece.push(entry);
    }
    if !piece.is_empty() || replace {
        messages.push(piece);
    }
    let count = messages.len();
    messages
        .into_iter()
        .enumerate()
        .map(|(index, entries)| ToPhone::Entries {
            session: session.to_owned(),
            replace: replace && index == 0,
            entries,
            more: index + 1 < count,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EntryKind;

    fn entry(id: u64, text: &str) -> Entry {
        Entry {
            id,
            kind: EntryKind::Agent,
            text: text.to_owned(),
            detail: String::new(),
            status: None,
            pictures: Vec::new(),
        }
    }

    fn parts(message: &ToPhone) -> (bool, &[Entry]) {
        match message {
            ToPhone::Entries {
                replace, entries, ..
            } => (*replace, entries),
            other => panic!("not entries: {other:?}"),
        }
    }

    fn more(message: &ToPhone) -> bool {
        match message {
            ToPhone::Entries { more, .. } => *more,
            other => panic!("not entries: {other:?}"),
        }
    }

    #[test]
    fn the_first_time_is_the_whole_transcript_then_only_what_changed() {
        let mut sent = Sent::default();
        let first = sent.changes("s", &[entry(1, "a"), entry(2, "b")]);
        assert_eq!(first.len(), 1);
        assert!(parts(&first[0]).0);
        let same = sent.changes("s", &[entry(1, "a"), entry(2, "b")]);
        assert_eq!(same, []);
        let next = sent.changes("s", &[entry(1, "a"), entry(2, "bb"), entry(3, "c")]);
        let (replace, entries) = parts(&next[0]);
        assert!(!replace);
        assert_eq!(entries.iter().map(|e| e.id).collect::<Vec<_>>(), [2, 3]);
    }

    #[test]
    fn a_tool_that_finishes_is_sent_again_though_its_text_is_the_same() {
        let tool = |status, detail: &str| Entry {
            kind: EntryKind::Tool,
            detail: detail.to_owned(),
            status: Some(status),
            ..entry(1, "Bash")
        };
        let mut sent = Sent::default();
        sent.changes("s", &[tool(crate::EntryStatus::Pending, "ls")]);
        let done = sent.changes("s", &[tool(crate::EntryStatus::Ok, "ls\n\nResult:\na")]);
        let (replace, entries) = parts(&done[0]);
        assert!(!replace);
        assert_eq!(entries[0].status, Some(crate::EntryStatus::Ok));
        assert!(entries[0].detail.contains("Result"));
        assert_eq!(
            sent.changes("s", &[tool(crate::EntryStatus::Ok, "ls\n\nResult:\na")]),
            []
        );
    }

    #[test]
    fn an_entry_taken_away_sends_the_whole_transcript_again() {
        let mut sent = Sent::default();
        sent.changes("s", &[entry(1, "a"), entry(2, "b")]);
        let again = sent.changes("s", &[entry(1, "a")]);
        assert_eq!(parts(&again[0]), (true, &[entry(1, "a")][..]));
        let empty = sent.changes("s", &[]);
        assert_eq!(
            parts(&empty[0]),
            (true, &[][..]),
            "an empty transcript replaces too"
        );
    }

    #[test]
    fn a_row_past_the_last_ones_kept_is_not_a_reason_to_send_everything() {
        let mut sent = Sent::default();
        let rows: Vec<Entry> = (0..=MAX_ROWS as u64).map(|id| entry(id, "a")).collect();
        sent.changes("s", &rows[..MAX_ROWS]);
        let next = sent.changes("s", &rows);
        assert_eq!(next.len(), 1);
        assert_eq!(
            parts(&next[0]),
            (false, &rows[MAX_ROWS..]),
            "only the new row"
        );
    }

    #[test]
    fn a_phone_that_came_is_told_everything() {
        let mut sent = Sent::default();
        sent.changes("s", &[entry(1, "a")]);
        sent.reset();
        assert_eq!(sent.changes("s", &[entry(1, "a")]).len(), 1);
    }

    #[test]
    fn a_worst_case_resend_stays_under_the_relays_limits() {
        // 256 KiB a frame and 100 frames a second, as the relay allows.
        const FRAME: usize = 256 * 1024;
        let mut sent = Sent::default();
        // Quotes and control characters, which JSON escapes to several bytes.
        let nasty = "\"\u{1}\n\\é".repeat(MAX_TEXT);
        let entries: Vec<Entry> = (0..MAX_ROWS * 2)
            .map(|id| Entry {
                detail: nasty.clone(),
                status: Some(crate::EntryStatus::Error),
                ..entry(id as u64, &nasty)
            })
            .collect();
        let messages = sent.changes("s", &entries);
        let mut rows = 0;
        for (index, message) in messages.iter().enumerate() {
            let (replace, entries) = parts(message);
            assert_eq!(replace, index == 0, "only the first replaces");
            assert_eq!(
                more(message),
                index + 1 < messages.len(),
                "all but the last say more follows"
            );
            let frame = serde_json::to_vec(message).unwrap().len();
            assert!(frame < FRAME, "{frame} bytes in message {index}");
            rows += entries.len();
        }
        assert_eq!(rows, MAX_ROWS, "only what the phone keeps");
    }

    #[test]
    fn long_text_is_cut_and_marked() {
        let mut sent = Sent::default();
        let long = "é".repeat(MAX_TEXT);
        let messages = sent.changes("s", &[entry(1, &long)]);
        let (_, entries) = parts(&messages[0]);
        assert!(entries[0].text.ends_with(CUT));
        assert!(entries[0].text.len() <= MAX_TEXT + CUT.len());
    }
}
