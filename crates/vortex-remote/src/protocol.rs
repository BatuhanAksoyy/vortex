//! What Vortex and the phone say to each other, as JSON before it is
//! encrypted.

use serde::{Deserialize, Serialize};

pub use crate::controls::{
    AccountUsage, Choice, Controls, Harness, HarnessAccounts, Meter, ModelChoice, Question,
};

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
    /// A subagent, its steps and report in its detail. A phone that does not
    /// know it shows its text.
    Subagent,
    /// A thought: its line as the desktop words it ("Thinking · ~214
    /// tokens"), its summary in `detail`. A phone that does not know it
    /// shows the line as plain text.
    Thought,
}

/// A picture in a row: what it is and how big, so the phone can ask for it
/// when the row is on screen and not before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureInfo {
    /// E.g. `image/png`; only the kinds in [`crate::pictures::allowed`].
    pub media_type: String,
    pub bytes: u64,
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
    /// Pictures in the row; their bytes come with `FromPhone::Picture`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<PictureInfo>,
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
        /// What a new session may be started on, which does not depend on
        /// a session: the phone starts one from its list.
        #[serde(default)]
        harnesses: Vec<Harness>,
    },
    /// The whole transcript of `session` when `replace`, else entries to
    /// add or change.
    Entries {
        session: String,
        replace: bool,
        entries: Vec<Entry>,
        /// More of this batch follows: a phone shows a whole transcript once
        /// it has all of it, never its first part alone.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        more: bool,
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
    /// The watched session's meters: usage, context, tokens, cache and
    /// subagents. Apart from `Controls`, which a phone redraws its settings
    /// from: these change with every request.
    Meters { session: String, meters: Vec<Meter> },
    /// Every account of every harness with its usage and limit, whichever
    /// session is watched.
    Accounts { harnesses: Vec<HarnessAccounts> },
    /// One piece of a picture the phone asked for: `parts` pieces make it,
    /// each `data` the base64 of a piece of the file, in order of `part`.
    Picture {
        session: String,
        entry: u64,
        index: u32,
        media_type: String,
        part: u32,
        parts: u32,
        data: String,
    },
    /// The picture asked for cannot be sent: gone, too big or not a kind sent.
    PictureMissing {
        session: String,
        entry: u64,
        index: u32,
    },
    /// Something the phone asked for was refused, and why.
    Refused { text: String },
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
        /// The uploads that go with it, by the ids `Attach` gave them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<String>,
    },
    /// One piece of a file to send with a message: `parts` pieces make it,
    /// each `data` the base64 of a piece, in order of `part`.
    Attach {
        session: String,
        upload: String,
        name: String,
        media_type: String,
        part: u32,
        parts: u32,
        data: String,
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
        /// An empty one is the harness's usual sign-in.
        account: String,
        /// The harness the account belongs to; empty or the session's own
        /// switches the account, another continues the chat there.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        harness: String,
    },
    /// Stops the turn that is running.
    Stop {
        session: String,
    },
    /// Asks for a picture of a row, which comes back in pieces.
    Picture {
        session: String,
        entry: u64,
        index: u32,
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
            attachments: Vec::new(),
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
        // Sessions from a Vortex before they carried harnesses.
        let older = r#"{"type":"sessions","sessions":[]}"#;
        let ToPhone::Sessions { harnesses, .. } = serde_json::from_str(older).unwrap() else {
            panic!("not sessions");
        };
        assert_eq!(harnesses, []);
        // Without a limit, as a Vortex that does not say sends it.
        assert!(
            !serde_json::to_string(&Controls::default())
                .unwrap()
                .contains("limit")
        );
        // Controls with fields missing, as a Vortex that sends fewer would.
        let sparse = r#"{"type":"controls","session":"c1"}"#;
        let ToPhone::Controls(controls) = serde_json::from_str(sparse).unwrap() else {
            panic!("not controls");
        };
        assert!(controls.models.is_empty() && !controls.running);
    }

    #[test]
    fn meters_and_subagent_rows_have_the_shape_the_phone_reads() {
        let meter = crate::Meter {
            name: "Context window".into(),
            value: "50k of 200k".into(),
            percent: Some(25),
            notes: Vec::new(),
        };
        let meters = ToPhone::Meters {
            session: "c1".into(),
            meters: vec![meter],
        };
        assert_eq!(
            serde_json::to_string(&meters).unwrap(),
            r#"{"type":"meters","session":"c1","meters":[{"name":"Context window","value":"50k of 200k","percent":25}]}"#
        );
        assert_eq!(
            serde_json::to_string(&EntryKind::Subagent).unwrap(),
            r#""subagent""#
        );
    }

    #[test]
    fn accounts_and_a_limit_have_the_shape_the_phone_reads() {
        let accounts = ToPhone::Accounts {
            harnesses: vec![crate::HarnessAccounts {
                id: "claude".into(),
                name: "Claude Code".into(),
                accounts: vec![crate::AccountUsage {
                    id: String::new(),
                    name: "me@example.com".into(),
                    detail: "Max".into(),
                    usual: true,
                    meters: Vec::new(),
                    limit: "Usage limit reached, resets 15:00".into(),
                }],
            }],
        };
        assert_eq!(
            serde_json::to_string(&accounts).unwrap(),
            r#"{"type":"accounts","harnesses":[{"id":"claude","name":"Claude Code","accounts":[{"id":"","name":"me@example.com","detail":"Max","usual":true,"limit":"Usage limit reached, resets 15:00"}]}]}"#
        );
        let limited = Controls {
            limit: "Usage limit reached".into(),
            ..Controls::default()
        };
        assert!(
            serde_json::to_string(&limited)
                .unwrap()
                .contains(r#""limit":"Usage limit reached""#)
        );
    }
}
