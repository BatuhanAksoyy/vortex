//! What Vortex and the phone say to each other, as JSON before it is
//! encrypted.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Idle,
    Running,
    /// The agent waits for the user to allow or deny something.
    Asking,
}

/// What the phone and Vortex say first: the version of this protocol, so a
/// phone app newer or older than Vortex knows what to expect. Fields added
/// later are optional and messages of a kind not known are ignored, by both.
pub const PROTOCOL: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub project: String,
    pub status: SessionStatus,
    /// The harness, such as `Claude Code`.
    #[serde(default)]
    pub harness: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub account: String,
}

/// The colors of one look of Vortex's theme, as `#rrggbb`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    pub background: String,
    pub surface: String,
    pub text: String,
    pub muted: String,
    pub border: String,
    pub accent: String,
    pub on_accent: String,
    pub danger: String,
    pub success: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    User,
    Agent,
    Tool,
    Notice,
}

/// One line of a session's transcript.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Stable within the session, so a changed entry replaces the old one.
    pub id: u64,
    pub kind: EntryKind,
    pub text: String,
    /// More of a tool call: what it was given and a cut-down result.
    #[serde(default)]
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToPhone {
    Hello {
        protocol: u32,
        /// Vortex's version.
        vortex: String,
    },
    /// The user's Vortex theme, in both looks; the phone picks one.
    Theme {
        name: String,
        light: Box<Palette>,
        dark: Box<Palette>,
    },
    Sessions {
        sessions: Vec<Session>,
    },
    /// The whole transcript of `session` when `replace`, else entries to
    /// add or change.
    Entries {
        session: String,
        replace: bool,
        entries: Vec<Entry>,
    },
    Permission {
        session: String,
        request: String,
        title: String,
        detail: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromPhone {
    /// Which session's transcript to stream.
    Watch {
        session: String,
    },
    Send {
        session: String,
        text: String,
    },
    Answer {
        session: String,
        request: String,
        allow: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_have_the_shape_the_phone_reads() {
        let sent = FromPhone::Send {
            session: "s1".into(),
            text: "hi".into(),
        };
        let json = serde_json::to_string(&sent).unwrap();
        assert_eq!(json, r#"{"type":"send","session":"s1","text":"hi"}"#);
        assert_eq!(serde_json::from_str::<FromPhone>(&json).unwrap(), sent);
        let status = serde_json::to_string(&SessionStatus::Asking).unwrap();
        assert_eq!(status, r#""asking""#);
        assert!(serde_json::from_str::<FromPhone>(r#"{"type":"nope"}"#).is_err());
    }
}
