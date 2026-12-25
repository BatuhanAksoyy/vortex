//! What the text of a stored user line stands for: the CLI writes commands,
//! pastes, reports and its own notes as the user's messages too.

use vortex_agent::{AgentEvent, PastMessage, TurnOutcome};

/// What the CLI writes as the user's message when a turn is interrupted.
const INTERRUPTED: &str = "[Request interrupted by user";

/// What a line of the user's text stands for: a message, a slash command
/// as typed, an interruption, or nothing worth showing (the CLI's notes).
pub(super) fn typed(text: &str) -> Option<PastMessage> {
    let text = unwrap_pastes(text);
    let text = text.trim();
    if text.starts_with(INTERRUPTED) {
        return Some(PastMessage::Agent(AgentEvent::TurnEnded(
            TurnOutcome::Interrupted,
        )));
    }
    if text.starts_with("<task-notification>") {
        return super::subagents::report(text);
    }
    if let Some(name) = tagged(text, "command-name") {
        // What it wrote is shown instead.
        if name == super::notes::RECAP {
            return None;
        }
        let command = match tagged(text, "command-args").filter(|args| !args.is_empty()) {
            Some(args) => format!("{name} {args}"),
            None => name.to_owned(),
        };
        return Some(PastMessage::User(command.into()));
    }
    if text.is_empty() || text.starts_with("<local-command-") || text.starts_with("<system-") {
        return None;
    }
    Some(PastMessage::User(text.into()))
}

/// Text pasted into Claude Code is stored wrapped in
/// `<pasted_content id="…">`; the user saw only the text.
fn unwrap_pastes(text: &str) -> String {
    const OPEN: &str = "<pasted_content";
    let mut rest = text.replace("</pasted_content>", "");
    while let Some(start) = rest.find(OPEN) {
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        rest.replace_range(start..=start + end, "");
    }
    rest
}

/// The trimmed text between `<tag>` and `</tag>`.
pub(super) fn tagged<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let start = text.find(&format!("<{tag}>"))? + tag.len() + 2;
    let end = start + text[start..].find(&format!("</{tag}>"))?;
    Some(text[start..end].trim())
}
