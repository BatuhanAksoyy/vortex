//! Asking for a conversation's name.

use gpui_kit::{App, Entity, Window};

use super::SessionList;
use crate::name_prompt::{self, Question};

/// Asks for a name for conversation `id`, called `current` so far. It then
/// shows in its tab and wherever else it is listed, in place of what the
/// harness calls it.
pub fn ask(
    id: String,
    current: String,
    sessions: &Entity<SessionList>,
    window: &mut Window,
    cx: &mut App,
) {
    let question = Question {
        title: "Rename session".into(),
        action: "Rename",
        initial: current,
    };
    let sessions = sessions.clone();
    let submit = move |name: &str, _: &mut Window, cx: &mut App| {
        anyhow::ensure!(!name.is_empty(), "Give the session a name.");
        sessions.update(cx, |sessions, cx| sessions.rename(&id, name, cx))
    };
    name_prompt::ask(question, submit, window, cx);
}
