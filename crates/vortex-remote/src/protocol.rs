//! What Vortex and the phone say to each other, as JSON before it is
//! encrypted.

use serde::{Deserialize, Serialize};

pub use crate::controls::{
    AccountUsage, Choice, Command, Controls, Harness, HarnessAccounts, Meter, ModelChoice, Question,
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

/// Which look a theme is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    Light,
    Dark,
}

/// A theme a phone may wear, as the one look it is made for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeChoice {
    pub name: String,
    pub look: Look,
    pub palette: Palette,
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
    /// When a message was sent or written, in milliseconds since the epoch;
    /// absent for rows with no time, and from a Vortex that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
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
    /// Every theme Vortex has, for a phone that lets its user pick the one it
    /// wears apart from Vortex's own choice.
    Themes { themes: Vec<ThemeChoice> },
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
        /// Whether `detail` is a file's path and the lines an edit removes
        /// and adds there, marked `-` and `+`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        edit: bool,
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
    /// The `/` commands the watched session's agent offers, for the phone's
    /// command menu. Apart from `Controls`, which is told on every turn:
    /// this list changes seldom and is long. An older phone ignores it.
    Commands {
        session: String,
        commands: Vec<Command>,
    },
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
    /// Rows older than the ones the phone has, which it asked for with
    /// `FromPhone::Earlier`: a page, newest part first, each part in
    /// order. `done` says there is nothing older still.
    Earlier {
        session: String,
        entries: Vec<Entry>,
        done: bool,
    },
    /// The picture asked for cannot be sent: gone, too big or not a kind sent.
    PictureMissing {
        session: String,
        entry: u64,
        index: u32,
    },
    /// A page of plain text the phone asked for: a subagent's whole
    /// account, or a commit's changes. `key` is what it asked, as it asked.
    Page {
        session: String,
        key: String,
        title: String,
        text: String,
    },
    /// The newest commits of the session's repository, which the phone
    /// asked for with `FromPhone::History`.
    History {
        session: String,
        commits: Vec<CommitInfo>,
    },
    /// Every process of the session's agent, which the phone asked for with
    /// `FromPhone::Processes`; `more` counts those left out.
    Processes {
        session: String,
        processes: Vec<ProcessRow>,
        more: usize,
    },
    /// Something the phone asked for was refused, and why.
    Refused { text: String },
}

/// A commit as a list shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitInfo {
    pub id: String,
    pub subject: String,
    pub author: String,
    /// When it was made, ready to show.
    pub date: String,
    /// The branches and tags pointing at it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
}

/// A process as the desktop's processes page shows it, its figures ready to
/// show; `depth` is how far below the agent it was started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessRow {
    pub pid: u32,
    pub depth: usize,
    /// The program, without its directory.
    pub name: String,
    pub command: String,
    pub cpu: String,
    pub memory: String,
    /// How long it has run.
    pub up: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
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
    /// Starts a session in the project of `from`, on `harness` and `account`.
    NewSession {
        from: String,
        harness: String,
        #[serde(default)]
        account: String,
    },
}

#[cfg(test)]
mod tests;
