//! Searching the conversations: by name, harness and branch as the user
//! types, and a moment later by what was said in them.

use std::{collections::HashMap, ops::Range, path::PathBuf, time::Duration};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, HighlightStyle, SharedString, StyledText, Task, TestSupportExt as _,
    component::ActiveTheme as _, div,
};
use vortex_agent::{FoundSession, PastSession};
use vortex_chat::{Backends, scale::ScaledText as _};

use super::{ConversationPicker, menu::Held};

/// How long nothing is typed before the texts are read.
const PAUSE: Duration = Duration::from_millis(300);
/// Fewer letters are said in nearly every conversation.
const SHORTEST: usize = 3;

/// The conversations the words were said in.
#[derive(Default)]
pub(super) struct Told {
    /// Where in each, by the conversation's id.
    found: HashMap<String, String>,
    looking: Option<Task<()>>,
}

impl Told {
    pub fn is_looking(&self) -> bool {
        self.looking.is_some()
    }
}

impl ConversationPicker {
    /// What the search holds, in lower case.
    pub(super) fn sought(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_lowercase()
    }

    /// Whether `words` are all in what the row of `held` names, or were said
    /// in it.
    pub(super) fn matches(&self, held: &Held, words: &str) -> bool {
        let session = &held.session;
        let harness = vortex_chat::agent_title(session.agent);
        let branch = held.branch().unwrap_or_default();
        let named = format!("{} {harness} {branch}", session.title);
        let named = named.to_lowercase();
        words.split_whitespace().all(|word| named.contains(word))
            || self.told.found.contains_key(&session.id)
    }

    /// Looks for what is typed in the conversations' texts, once the user
    /// stops typing.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let words = self.sought(cx);
        // What longer words are still found in stays while they are looked
        // for.
        let still = |said: &String| !words.is_empty() && mark(said, &words).is_some();
        self.told.found.retain(|_, said| still(said));
        self.told.looking = self.reading_texts(words, cx);
        cx.notify();
    }

    fn reading_texts(&self, words: String, cx: &mut Context<Self>) -> Option<Task<()>> {
        if words.chars().count() < SHORTEST {
            return None;
        }
        let (backends, folders) = (self.backends.clone()?, self.folders());
        Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            for folder in folders {
                let looks = look_in(&backends, &folder, &words);
                let found = cx.background_spawn(looks).await;
                let _ = this.update(cx, |this, cx| this.found(found, cx));
            }
            let _ = this.update(cx, |this, cx| {
                this.told.looking = None;
                cx.notify();
            });
        }))
    }

    fn found(&mut self, found: Vec<FoundSession>, cx: &mut Context<Self>) {
        let found = found.into_iter().map(|found| (found.id, found.snippet));
        self.told.found.extend(found);
        cx.notify();
    }

    /// The project's folder and those of its worktrees.
    fn folders(&self) -> Vec<PathBuf> {
        let mut folders = vec![self.project.clone()];
        let trees = self.kept.iter().filter_map(|kept| kept.worktree.as_ref());
        for tree in trees {
            if !folders.contains(&tree.folder) {
                folders.push(tree.folder.clone());
            }
        }
        folders
    }

    /// Where in `session` the words were said, with them marked.
    pub(super) fn told_in(&self, session: &PastSession, cx: &App) -> Option<AnyElement> {
        let said = self.told.found.get(&session.id)?.clone();
        let theme = cx.theme();
        let marked = HighlightStyle {
            background_color: Some(theme.warning.opacity(0.3)),
            ..HighlightStyle::default()
        };
        let at = mark(&said, &self.sought(cx)).map(|at| (at, marked));
        let line = div()
            .id("conversation-said")
            .test_support()
            .aria_label(SharedString::from(said.clone()))
            .w_full()
            .truncate()
            .text_caption()
            .text_color(theme.muted_foreground)
            .child(StyledText::new(said).with_highlights(at));
        Some(line.into_any_element())
    }
}

/// What every harness finds in `folder`; one that cannot look finds none.
fn look_in(
    backends: &Backends,
    folder: &std::path::Path,
    words: &str,
) -> impl Future<Output = Vec<FoundSession>> + Send + use<> {
    let looks = backends.iter().map(|backend| {
        let (agent, look) = (backend.name(), backend.search_sessions(folder, words));
        async move {
            look.await.unwrap_or_else(|error| {
                log::info!("cannot search the conversations of {agent}: {error:#}");
                Vec::new()
            })
        }
    });
    let looks = futures::future::join_all(looks);
    async move { looks.await.into_iter().flatten().collect() }
}

/// Where `said` holds `words`, given in lower case. By letters: a letter's
/// lower case may take more bytes than it does.
fn mark(said: &str, words: &str) -> Option<Range<usize>> {
    said.char_indices().find_map(|(start, _)| {
        let mut lower = String::new();
        let mut letters = said[start..].char_indices();
        let end = letters.find_map(|(at, letter)| {
            lower.extend(letter.to_lowercase());
            (lower.len() >= words.len()).then_some(start + at + letter.len_utf8())
        })?;
        (lower == words).then_some(start..end)
    })
}

#[cfg(test)]
mod tests {
    use super::mark;

    #[test]
    fn the_words_are_marked_in_any_case_and_script() {
        let said = "İzmir: Retry the queue";
        let at = mark(said, "retry the").unwrap();
        assert_eq!(&said[at], "Retry the");
        assert_eq!(mark(said, "retry a"), None);
        assert_eq!(mark("ab", "abc"), None);
    }
}
