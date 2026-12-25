//! What a paired phone lists a chat by, and the messages it sends to it.

use std::path::PathBuf;

use gpui_kit::{Context, Window};
use vortex_agent::{Message, PermissionMode};

use super::{ChatView, remote_rows::entry_time};
use crate::{
    agent_state,
    entry_view::links,
    failure, slash,
    transcript::{Entry, Status, Tone},
};

/// How much of the agent's last words a list shows.
const SAID_CHARS: usize = 120;

/// How a chat stands that does nothing now, where that is not simply idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Failed,
    Limited,
    SignedOut,
}

/// What a phone lists a chat by, beside its title.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub harness: String,
    pub model: String,
    pub account: String,
    /// Whether nothing is asked in its permission mode.
    pub unasked: bool,
    /// The mode a chat started from this one begins in, by its name; empty
    /// when the agent's own settings decide it.
    pub starts_in: String,
    pub standing: Option<Standing>,
    /// The start of what the agent said last, and when, in milliseconds
    /// since the epoch.
    pub said: String,
    pub at: Option<u64>,
}

impl ChatView {
    /// The harness, model and account the phone lists the chat with.
    #[must_use]
    pub fn remote_facts(&self, cx: &gpui_kit::App) -> Facts {
        let (said, at) = self.last_said();
        let starts_in = self.known_mode().or_else(|| self.mode_after_plan());
        let words = |mode| agent_state::mode_words(self.backend.as_ref(), mode).0;
        Facts {
            unasked: self.mode() == PermissionMode::BypassPermissions,
            starts_in: starts_in.map_or_default(|mode| words(mode).to_owned()),
            standing: self.standing(),
            said,
            at,
            harness: crate::agent_title(self.agent_name()).to_owned(),
            model: self
                .agent
                .selected_model()
                .map_or_else(String::new, |model| model.name.clone()),
            account: self
                .account()
                .map_or_else(String::new, |id| self.account_label(id, cx)),
        }
    }

    /// What keeps the chat from going on by itself.
    fn standing(&self) -> Option<Standing> {
        if self.status() == Status::Running {
            return None;
        }
        if !self.remote_limit().is_empty() {
            return Some(Standing::Limited);
        }
        if self.is_signed_out() {
            return Some(Standing::SignedOut);
        }
        let failure = self.transcript.failure()?;
        let signed_out = failure::kind(failure.text) == failure::Kind::SignedOut;
        let stopped = failure.tone == Tone::Stopped || signed_out && failure.moved_on;
        (!stopped).then_some(Standing::Failed)
    }

    /// The first words of the agent's last message, without its markup, and
    /// when it was written.
    fn last_said(&self) -> (String, Option<u64>) {
        let last = (0..self.transcript.len())
            .rev()
            .filter_map(|at| self.transcript.entry(at))
            .find_map(|(_, entry)| match entry {
                Entry::Text { text, .. } if !text.trim().is_empty() => {
                    Some((plain_start(text), entry_time(entry)))
                }
                _ => None,
            });
        last.unwrap_or_default()
    }

    /// Where the file is that a row's text calls `name`, if it is there.
    #[must_use]
    pub fn remote_file(&self, name: &str) -> Option<PathBuf> {
        links::find_file(name, &self.cwd)
    }

    /// How much there is to see: rows, which changes as the chat goes on.
    #[must_use]
    pub fn remote_len(&self) -> usize {
        self.transcript.len()
    }

    /// Whether a turn is running.
    #[must_use]
    pub fn remote_running(&self) -> bool {
        self.status() == Status::Running
    }

    /// Sends `message`, written on the phone, as the user's next one, or
    /// runs it as the desktop's composer does when it is a command Vortex
    /// answers itself; `Ok(false)` when it is not sent, `Err` saying why a
    /// command was refused.
    pub fn remote_send(
        &mut self,
        mut message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool, String> {
        if let Some(command) = slash::native(&message.text) {
            return self.remote_native(command, window, cx).map(|()| true);
        }
        if let Some(text) = slash::canonical(&message.text, self.agent.commands()) {
            message.text = text;
        }
        Ok(self.submit(message, window, cx))
    }
}

/// The first line of `text` that says something, with no Markdown marks.
fn plain_start(text: &str) -> String {
    let mut lines = text.lines().map(str::trim);
    let line = lines.find(|line| line.contains(char::is_alphanumeric));
    let line = line.unwrap_or_default();
    let words = line.trim_start_matches(['#', '>', '-', '*', ' ']);
    let words = words.replace(['`', '*'], "");
    let said: String = words.chars().take(SAID_CHARS).collect();
    let more = if said.len() < words.len() { "…" } else { "" };
    format!("{}{more}", said.trim_end())
}

#[cfg(test)]
mod tests {
    use super::plain_start;

    #[test]
    fn a_list_shows_the_first_words_plain() {
        let said = "\n## All **60** `sync` tests pass.\n\nMore below.";
        assert_eq!(plain_start(said), "All 60 sync tests pass.");
        assert_eq!(plain_start("---\nok"), "ok");
        let long = plain_start(&"word ".repeat(60));
        assert!(long.ends_with("word…"), "{long}");
    }
}
