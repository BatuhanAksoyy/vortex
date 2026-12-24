//! Failures as the user reads them. Agents pass on what the server or a
//! crash wrote, JSON and stack traces included.

use std::time::SystemTime;

use serde::Deserialize as _;
use serde_json::Value;
use vortex_agent::{Retry, RetryCause};

/// How far an error's own words may run before they are cut.
const MAX_CHARS: usize = 200;

/// What a failure is about, which says what helps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The agent's server does not take the account's sign-in.
    SignedOut,
    /// The conversation no longer fits the model's context.
    TooLong,
    Other,
}

/// How each agent says it has no sign-in the server takes. They tell it in
/// a sentence for a person, and in no field.
const SIGNED_OUT: &[&str] = &[
    "please run /login",
    "not logged in",
    "authentication_error",
    "authentication required",
    "invalid api key",
    "log out and sign in again",
    "sign in again",
    "oauth token has expired",
    "401 unauthorized",
];
const TOO_LONG: &[&str] = &[
    "prompt is too long",
    "context window",
    "context_length_exceeded",
];

pub fn kind(text: &str) -> Kind {
    let text = text.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|words| text.contains(words));
    if says(SIGNED_OUT) {
        Kind::SignedOut
    } else if says(TOO_LONG) {
        Kind::TooLong
    } else {
        Kind::Other
    }
}

/// What ended a turn of `agent`'s, in a sentence; `None` when `text` already
/// reads as one.
pub fn of_turn(text: &str, agent: &str) -> Option<String> {
    match kind(text) {
        Kind::SignedOut => Some(format!("You're not signed in to {agent}.")),
        Kind::TooLong => Some("This conversation is too long for the model.".to_owned()),
        Kind::Other => sentence(text),
    }
}

/// What went wrong, in a sentence; `None` when `text` already reads as one.
pub fn sentence(text: &str) -> Option<String> {
    if let Some(sentence) = server_error(text) {
        return Some(sentence);
    }
    text.lines().nth(1)?;
    // A stack trace opens with the code that threw; the error itself is
    // the line named after its type, `TypeError: …`.
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.clone().next()?;
    let error = lines.find(|line| names_an_error(line)).unwrap_or(first);
    let lead = first.split_once(": ").map_or("", |(lead, _)| lead);
    let whole = if error == first || lead != SESSION_ENDED {
        error.to_owned()
    } else {
        format!("{SESSION_ENDED}: {error}")
    };
    Some(cut(&whole))
}

/// Why the agent waits, when it asks again and how often it did:
/// `The server is busy. Trying again in 4s (2 of 10)`.
pub fn waiting(retry: &Retry, now: SystemTime) -> String {
    let why = match retry.cause {
        RetryCause::Busy => "The server is busy",
        RetryCause::RateLimit => "Too many requests at once",
        RetryCause::SignIn => "The sign-in was not accepted",
        RetryCause::Connection => "No connection to the server",
        RetryCause::Server => "The server could not answer",
    };
    let left = retry.at.and_then(|at| at.duration_since(now).ok());
    let left = left.map(|left| left.as_secs_f32().ceil());
    let when = match left.filter(|left| *left > 0.) {
        Some(left) => format!(" in {left}s"),
        None => String::new(),
    };
    let of = retry.of.map_or_else(String::new, |of| format!(" of {of}"));
    format!("{why}. Trying again{when} ({}{of})", retry.attempt)
}

/// How the notice of an agent's process that failed begins.
pub const SESSION_ENDED: &str = "Session ended";

fn names_an_error(line: &str) -> bool {
    line.split_once(':').is_some_and(|(kind, _)| {
        kind.ends_with("Error") && kind.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

/// The sentence for the server's error JSON somewhere in `text`:
/// `{"type":"error","error":{"type":"overloaded_error","message":"…"}}`.
fn server_error(text: &str) -> Option<String> {
    let json = &text[text.find('{')?..];
    let error = Value::deserialize(&mut serde_json::Deserializer::from_str(json)).ok()?;
    let error = error.get("error")?;
    let sentence = match error.get("type").and_then(Value::as_str) {
        Some("overloaded_error") => "The server is overloaded right now. Try again in a moment.",
        Some("api_error" | "timeout_error") => {
            "The server could not answer. Try again in a moment."
        }
        Some("rate_limit_error") => "Too many requests at once. Wait a little, then try again.",
        _ => return error.get("message")?.as_str().map(cut),
    };
    Some(sentence.to_owned())
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(MAX_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_server_error_is_told_without_its_json() {
        let overloaded = "API Error: 529 {\"type\":\"error\",\"error\":\
             {\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}} · try later";
        assert!(
            sentence(overloaded)
                .unwrap()
                .contains("overloaded right now")
        );
        let other = r#"{"error":{"type":"invalid_request_error","message":"Bad request"}}"#;
        assert_eq!(sentence(other).unwrap(), "Bad request");
    }

    #[test]
    fn each_agents_words_for_a_lost_sign_in_read_the_same() {
        for told in [
            "Not logged in · Please run /login",
            "Invalid API key · Fix external API key",
            "Your access token could not be refreshed. Please log out and sign in again.",
            "provider authentication required",
            "Session ended: Authentication required",
            "unexpected status 401 Unauthorized: Incorrect API key",
        ] {
            assert_eq!(kind(told), Kind::SignedOut, "{told}");
            assert_eq!(
                of_turn(told, "Codex").unwrap(),
                "You're not signed in to Codex."
            );
        }
        assert_eq!(kind("Prompt is too long"), Kind::TooLong);
        assert_eq!(kind("The server is overloaded"), Kind::Other);
    }

    #[test]
    fn a_wait_says_why_and_for_how_long() {
        let now = SystemTime::UNIX_EPOCH;
        let mut retry = Retry {
            cause: RetryCause::Busy,
            attempt: 2,
            of: Some(10),
            at: Some(now + Duration::from_millis(3_500)),
        };
        assert_eq!(
            waiting(&retry, now),
            "The server is busy. Trying again in 4s (2 of 10)"
        );
        retry = Retry {
            cause: RetryCause::Connection,
            of: None,
            ..retry
        };
        let later = now + Duration::from_secs(5);
        assert_eq!(
            waiting(&retry, later),
            "No connection to the server. Trying again (2)"
        );
    }

    #[test]
    fn a_stack_trace_is_told_by_its_error() {
        let crash = "Session ended: file:///cli.js:12\n  throw new Error()\n  ^\n\n\
             TypeError: x is not a function\n    at run (file:///cli.js:12:3)";
        assert_eq!(
            sentence(crash).unwrap(),
            "Session ended: TypeError: x is not a function"
        );
    }

    #[test]
    fn what_reads_as_a_sentence_is_left_alone() {
        assert_eq!(sentence("Fable 5.2 requires usage credits."), None);
        assert_eq!(sentence("Session ended: claude exited with 1"), None);
        assert_eq!(sentence("Unexpected { in the settings"), None);
    }
}
