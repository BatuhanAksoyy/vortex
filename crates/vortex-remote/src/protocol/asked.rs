//! What the phone asks of Vortex.

use serde::{Deserialize, Serialize};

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
        /// Sent once the usage limit in force opens.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
        /// What Vortex says it got the message by, with `ToPhone::Received`;
        /// a message sent again under the same one is the same message.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        receipt: String,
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
        /// Allowed for what the session asks later too, where the request
        /// offered it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        lasting: bool,
        /// What the agent is told when it is not allowed.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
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
    /// Drops the message `message` of the controls' `waiting`.
    Unqueue {
        session: String,
        message: String,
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
    /// Asks for the rows before the one with id `before`, the oldest the
    /// phone has, as `ToPhone::Earlier`. The phone keeps only the latest
    /// rows of a long chat until it asks.
    Earlier {
        session: String,
        before: u64,
    },
    /// Asks for everything a subagent did, as `ToPhone::Page` under the key
    /// `subagent:<entry>`.
    Subagent {
        session: String,
        entry: u64,
    },
    /// Asks for the whole of a row that was cut, as `ToPhone::Page` under the
    /// key `row:<entry>`.
    Row {
        session: String,
        entry: u64,
    },
    /// Asks for a file of the session's project, as `ToPhone::Page` under
    /// the key `file:<path>`.
    File {
        session: String,
        path: String,
    },
    /// Asks for the session's subagents.
    Agents {
        session: String,
    },
    /// Stops one subagent, and not the turn.
    StopAgent {
        session: String,
        entry: u64,
    },
    /// Asks for the session's terminals.
    Terminals {
        session: String,
    },
    /// Interrupts what runs in terminal `number`, as Ctrl+C does.
    StopTerminal {
        session: String,
        number: u32,
    },
    /// Asks for what is not committed in the session's repository.
    Changes {
        session: String,
    },
    /// Asks for the lines `path` differs by from the last commit, as
    /// `ToPhone::Page` under the key `change:<path>`.
    Change {
        session: String,
        path: String,
    },
    /// Commits `files`, whole, with `message`.
    MakeCommit {
        session: String,
        files: Vec<String>,
        message: String,
    },
    /// Pushes the session's branch; one the settings protect only when
    /// `sure`.
    Push {
        session: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sure: bool,
    },
    /// Asks for every process of the session's agent, as `ToPhone::Page`
    /// under the key `processes`.
    Processes {
        session: String,
    },
    /// Asks for the newest commits of the session's repository.
    History {
        session: String,
    },
    /// Asks for what commit `id` changed, as `ToPhone::Page` under the key
    /// `commit:<id>`.
    Commit {
        session: String,
        id: String,
    },
    /// Starts a session on `harness` and `account`, in the project of the
    /// session `from` or in the one of `ToPhone::Sessions` with that id.
    NewSession {
        from: String,
        harness: String,
        #[serde(default)]
        account: String,
    },
    /// Closes the session's tab; its conversation stays with Vortex's
    /// others.
    CloseSession {
        session: String,
    },
}
