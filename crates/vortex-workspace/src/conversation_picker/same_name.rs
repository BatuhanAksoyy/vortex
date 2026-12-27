//! Telling conversations of one name apart: harnesses name them after the
//! first message, so several tries of one thing are all called the same.
//! Those rows say how much was said in each and what came last.

use std::collections::{HashMap, HashSet};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, SharedString, Task, TestSupportExt as _, component::ActiveTheme as _,
    div,
};
use vortex_agent::{AgentEvent, PastMessage, Pending};
use vortex_chat::scale::ScaledText as _;

use super::{ConversationPicker, menu::Held};

/// More than this are not read: each is a whole transcript.
const MOST: usize = 24;
/// How much of what came last is kept, in characters.
const LENGTH: usize = 160;

#[derive(Default)]
pub(super) struct Said {
    /// The line for each conversation read, by its id; empty where there is
    /// nothing to tell.
    lines: HashMap<String, String>,
    reading: Option<Task<()>>,
}

impl ConversationPicker {
    /// Reads those whose name another has too, one after the other.
    pub(super) fn tell_apart(&mut self, cx: &mut Context<Self>) {
        let twins = self.unread_twins(cx);
        let reads: Vec<_> = twins
            .iter()
            .filter_map(|held| self.transcript(held))
            .collect();
        if reads.is_empty() {
            return;
        }
        self.said.reading = Some(cx.spawn(async move |this, cx| {
            for (id, read) in reads {
                let line = cx.background_spawn(line_of(read)).await;
                let _ = this.update(cx, |this, cx| this.set_apart(id, line, cx));
            }
        }));
    }

    fn set_apart(&mut self, id: String, line: String, cx: &mut Context<Self>) {
        self.said.lines.insert(id, line);
        cx.notify();
    }

    fn transcript(&self, held: &Held) -> Option<(String, Pending<Vec<PastMessage>>)> {
        let id = held.session.id.clone();
        let mut backends = self.backends.as_ref()?.iter();
        let backend = backends.find(|backend| backend.name() == held.session.agent)?;
        let tree = held.worktree.as_ref().map(|tree| tree.folder.as_path());
        let read = backend.past_messages(tree.unwrap_or(&self.project), &id);
        Some((id, read))
    }

    fn unread_twins(&self, cx: &App) -> Vec<Held> {
        let own = self.sessions.read(cx).sessions().iter();
        let own = own.map(|session| Held {
            session: session.clone(),
            worktree: None,
        });
        let all: Vec<_> = self.kept.iter().cloned().chain(own).collect();
        let mut seen = HashSet::new();
        let twice = all.iter().map(|held| held.session.title.as_str());
        let twice: HashSet<_> = twice.filter(|title| !seen.insert(*title)).collect();
        let twins = all.iter().filter(|held| {
            twice.contains(held.session.title.as_str())
                && !self.said.lines.contains_key(&held.session.id)
        });
        twins.take(MOST).cloned().collect()
    }

    /// What tells the row of `held` from those of the same name.
    pub(super) fn apart(&self, held: &Held, cx: &App) -> Option<AnyElement> {
        let line = self.said.lines.get(&held.session.id)?;
        if line.is_empty() {
            return None;
        }
        let line = SharedString::from(line.clone());
        let row = div()
            .id("conversation-apart")
            .test_support()
            .aria_label(line.clone())
            .w_full()
            .truncate()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(line);
        Some(row.into_any_element())
    }
}

async fn line_of(read: Pending<Vec<PastMessage>>) -> String {
    read.await.map_or_default(|messages| summary(&messages))
}

/// "12 messages · The last thing that was said".
fn summary(messages: &[PastMessage]) -> String {
    let mut texts: Vec<String> = Vec::new();
    let mut block = None;
    for message in messages {
        match message {
            PastMessage::User(message) => {
                block = None;
                texts.push(message.text.clone());
            }
            PastMessage::Agent(AgentEvent::TextDelta { block: of, text }) => {
                match texts.last_mut() {
                    Some(last) if block.as_ref() == Some(of) => last.push_str(text),
                    _ => texts.push(text.clone()),
                }
                block = Some(of.clone());
            }
            PastMessage::Agent(_) => {}
        }
    }
    let last = texts.last().map_or_default(String::as_str);
    let words: Vec<_> = last.split_whitespace().collect();
    let last: String = words.join(" ").chars().take(LENGTH).collect();
    match texts.len() {
        0 => String::new(),
        1 => format!("1 message · {last}"),
        count => format!("{count} messages · {last}"),
    }
}

#[cfg(test)]
mod tests {
    use vortex_agent::BlockKey;

    use super::*;

    #[test]
    fn a_line_counts_the_messages_and_quotes_the_last() {
        let said = |message: &str, text: &str| {
            PastMessage::Agent(AgentEvent::TextDelta {
                block: BlockKey {
                    message_id: message.to_owned(),
                    index: 0,
                },
                text: text.to_owned(),
            })
        };
        assert_eq!(summary(&[]), "");
        let asked = PastMessage::User("Start".into());
        assert_eq!(summary(std::slice::from_ref(&asked)), "1 message · Start");
        let all = [
            asked,
            said("a", "Working"),
            said("b", "All "),
            said("b", "done.\nBye"),
        ];
        assert_eq!(summary(&all), "3 messages · All done. Bye");
    }
}
