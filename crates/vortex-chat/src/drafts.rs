//! Messages written and not sent, kept by conversation as the phone keeps
//! its own, so one is there again wherever its conversation is opened.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use gpui_kit::{App, Global};
use serde::{Deserialize, Serialize};

use crate::attachment::Attachment;

/// How long a draft nobody came back to is kept.
const KEPT_FOR: Duration = Duration::from_hours(30 * 24);

/// What the message box held.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pasted: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<PathBuf>,
    /// Pictures and notes, too large for the file: kept while Vortex runs.
    #[serde(skip)]
    pub others: Vec<Attachment>,
    /// Seconds since the Unix epoch.
    #[serde(default)]
    changed_at: u64,
}

impl Draft {
    pub fn new(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        let attached = !self.pasted.is_empty() || !self.files.is_empty() || !self.others.is_empty();
        !attached && self.text.trim().is_empty()
    }

    /// Adds `more` after what is written.
    pub fn append(&mut self, more: Self) {
        if !self.text.trim().is_empty() && !more.text.is_empty() {
            self.text.push_str("\n\n");
        }
        self.text.push_str(&more.text);
        self.pasted.extend(more.pasted);
        self.files.extend(more.files);
        self.others.extend(more.others);
    }
}

#[derive(Debug, Default)]
pub struct Drafts {
    /// `None` keeps them in memory only, as in tests.
    file: Option<PathBuf>,
    /// By conversation, or by a name of its own for a chat with none yet.
    drafts: BTreeMap<String, Draft>,
}

impl Global for Drafts {}

impl Drafts {
    /// The drafts kept in `file`, without those too old.
    #[must_use]
    pub fn load(file: PathBuf) -> Self {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut drafts: BTreeMap<String, Draft> = serde_json::from_str(&text).unwrap_or_default();
        let oldest = seconds(SystemTime::now()).saturating_sub(KEPT_FOR.as_secs());
        drafts.retain(|_, draft| draft.changed_at >= oldest);
        Self {
            file: Some(file),
            drafts,
        }
    }

    pub fn of(key: &str, cx: &App) -> Option<Draft> {
        cx.try_global::<Self>()?.drafts.get(key).cloned()
    }

    /// Keeps `draft` for `key`; an empty one is forgotten. Whether anything
    /// changed.
    pub fn keep(key: &str, mut draft: Draft, cx: &mut App) -> bool {
        let this = cx.default_global::<Self>();
        let before = this.drafts.get(key);
        draft.changed_at = before.map_or(0, |before| before.changed_at);
        if before.map_or(draft.is_empty(), |before| *before == draft) {
            return false;
        }
        if draft.is_empty() {
            this.drafts.remove(key);
        } else {
            draft.changed_at = seconds(SystemTime::now());
            this.drafts.insert(key.to_owned(), draft);
        }
        if let Some(file) = &this.file
            && let Err(error) = save(file, &this.drafts)
        {
            log::warn!("cannot keep the messages being written: {error:#}");
        }
        true
    }
}

fn save(file: &Path, drafts: &BTreeMap<String, Draft>) -> anyhow::Result<()> {
    use anyhow::Context as _;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
    }
    // Renamed over the file, so a crash mid-write leaves the previous one.
    let temporary = file.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_string(drafts)?)
        .with_context(|| format!("cannot write {}", temporary.display()))?;
    std::fs::rename(&temporary, file).with_context(|| format!("cannot write {}", file.display()))
}

fn seconds(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_ones_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("drafts.json");
        let draft = |changed_at| Draft {
            text: "half a thought".into(),
            changed_at,
            ..Draft::default()
        };
        let now = seconds(SystemTime::now());
        let drafts = [("new", draft(now)), ("old", draft(now - 31 * 24 * 3600))];
        let drafts = drafts.map(|(key, draft)| (key.to_owned(), draft));
        save(&file, &BTreeMap::from(drafts)).unwrap();
        let loaded = Drafts::load(file);
        assert_eq!(loaded.drafts.into_keys().collect::<Vec<_>>(), ["new"]);
    }
}
