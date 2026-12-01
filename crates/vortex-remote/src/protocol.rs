//! What Vortex and the phone say to each other, as JSON before it is
//! encrypted.

use serde::{Deserialize, Serialize};

pub use crate::controls::{Choice, Controls, Harness, ModelChoice, Question};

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
    /// A quiet fill, Vortex's `muted.background`. A Vortex that does not send
    /// it leaves it empty and the phone mixes one from the others.
    #[serde(default)]
    pub fill: String,
    /// The border of a text field, Vortex's `input.border`; as `fill`.
    #[serde(default)]
    pub field: String,
}

/// How a step of the transcript went, which its dot on the timeline shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryStatus {
    /// A tool still running.
    Pending,
    Ok,
    Error,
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
    /// For a tool or a notice, how it went; the phone ignores it when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<EntryStatus>,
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
        /// Set when the agent asks questions rather than for permission; the
        /// phone answers them with `answer_questions`.
        #[serde(default)]
        questions: Vec<Question>,
    },
    /// What the watched session is set to and may be set to. A phone shows a
    /// control only for what this carries, so an older Vortex shows none.
    Controls(Box<Controls>),
    /// Something the phone asked for was refused, and why.
    Refused {
        text: String,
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
    /// The answers to the questions of `request`, one string for each in
    /// order; several choices are joined with ", ".
    AnswerQuestions {
        session: String,
        request: String,
        answers: Vec<String>,
    },
    SetModel {
        session: String,
        model: String,
    },
    SetEffort {
        session: String,
        effort: String,
    },
    SetMode {
        session: String,
        mode: String,
    },
    SetAccount {
        session: String,
        account: String,
    },
    /// Stops the turn that is running.
    Stop {
        session: String,
    },
    /// Starts a session in the project of `from`, on `harness` and `account`.
    NewSession {
        from: String,
        harness: String,
        #[serde(default)]
        account: String,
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

    #[test]
    fn the_messages_for_controls_round_trip_and_an_older_frame_still_reads() {
        let set = FromPhone::SetModel {
            session: "c1".into(),
            model: "opus".into(),
        };
        let json = serde_json::to_string(&set).unwrap();
        assert_eq!(
            json,
            r#"{"type":"set_model","session":"c1","model":"opus"}"#
        );
        assert_eq!(serde_json::from_str::<FromPhone>(&json).unwrap(), set);
        let new = r#"{"type":"new_session","from":"c1","harness":"claude"}"#;
        let new: FromPhone = serde_json::from_str(new).unwrap();
        assert_eq!(
            new,
            FromPhone::NewSession {
                from: "c1".into(),
                harness: "claude".into(),
                account: String::new()
            },
            "an account left out is none"
        );
        let answers = FromPhone::AnswerQuestions {
            session: "c1".into(),
            request: "r".into(),
            answers: vec!["Red, Blue".into(), "yes".into()],
        };
        let json = serde_json::to_string(&answers).unwrap();
        assert_eq!(serde_json::from_str::<FromPhone>(&json).unwrap(), answers);
        // A permission from a Vortex before questions existed has none.
        let older =
            r#"{"type":"permission","session":"c1","request":"r","title":"t","detail":"d"}"#;
        let ToPhone::Permission { questions, .. } = serde_json::from_str(older).unwrap() else {
            panic!("not a permission");
        };
        assert_eq!(questions, []);
        // Controls with fields missing, as a Vortex that sends fewer would.
        let sparse = r#"{"type":"controls","session":"c1"}"#;
        let ToPhone::Controls(controls) = serde_json::from_str(sparse).unwrap() else {
            panic!("not controls");
        };
        assert!(controls.models.is_empty() && !controls.running);
    }
}
