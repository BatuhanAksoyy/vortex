//! What Vortex and the phone say to each other, as JSON before it is
//! encrypted.

use serde::{Deserialize, Serialize};

mod asked;
mod pages;

pub use asked::FromPhone;
pub use pages::{AgentRow, ChangedFile, Changes, CommitInfo, ProcessRow, TerminalRow};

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

/// How a session that does nothing now stands: what a person looking at a
/// list of them wants to be told without opening each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    /// Its last turn ended, and the phone has not shown it since.
    Done,
    /// Its last turn failed.
    Failed,
    /// A usage limit stops it.
    Limited,
    /// Its account has to sign in again.
    SignedOut,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// What Vortex calls it while it runs; another after it starts again.
    pub id: String,
    /// What its harness stores it under, which stays; empty with nothing
    /// said yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub conversation: String,
    pub title: String,
    pub project: String,
    pub status: SessionStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
    /// The start of what the agent said last, and when, in milliseconds
    /// since the epoch.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// Whether its agent asks for nothing before it acts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unasked: bool,
    /// The permission mode a session started from it begins in, by its name;
    /// empty when the agent's own settings decide it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub starts_in: String,
    /// The harness, such as `Claude Code`.
    #[serde(default)]
    pub harness: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub account: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_on: Option<StartsOn>,
}

/// What a session started somewhere runs on unless the phone picks another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartsOn {
    /// The harness by its id, as `FromPhone::NewSession` names it.
    pub harness: String,
    /// Empty for the harness's usual sign-in.
    #[serde(default)]
    pub account: String,
}

/// A project a phone may start a session in with none open there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectChoice {
    /// What `FromPhone::NewSession` calls it in `from`.
    pub id: String,
    pub name: String,
    /// The folder it is in, to tell two of one name apart.
    pub place: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_on: Option<StartsOn>,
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
    /// Whether the row holds more than was sent; the whole of it comes with
    /// `FromPhone::Row`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// Whether `detail` is a file's path and the lines an edit changes in
    /// it, marked `-` and `+`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edit: bool,
    /// The project's files `text` names, or an edit changes, which open with
    /// `FromPhone::File`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// What a phone is told of a request beside its title and detail.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answers {
    /// The words of the two answers; empty is "Allow" and "Deny".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub yes: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub no: String,
    /// The answer that also holds for what the session asks later, in the
    /// desktop's words; empty when there is none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lasting: String,
    /// What that one lets through beside what is asked.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub allows: String,
    /// Whether the agent is told why, when the answer is no.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub note: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToPhone {
    Hello {
        protocol: u32,
        /// Vortex's version.
        vortex: String,
        /// Whether a message with a `receipt` is answered by `Received`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        receipts: bool,
    },
    /// The message sent with `receipt` came. `taken` when it went on to the
    /// session; why it did not comes as `Refused`.
    Received { receipt: String, taken: bool },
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
        /// Where one may be started with no session there; none when the
        /// user keeps that to the computer.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        projects: Vec<ProjectChoice>,
        /// Whether `FromPhone::CloseSession` closes one.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        closes: bool,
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
        #[serde(default, flatten)]
        answers: Answers,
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
    /// account, a commit's changes, a row that was cut, a file. `key` is what
    /// it asked, as it asked.
    Page {
        session: String,
        key: String,
        title: String,
        text: String,
        /// Whether the text ends before what it is of does.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        cut: bool,
        /// For a file that is a picture: what it is, and the row to ask for
        /// it by with `FromPhone::Picture`, at index 0.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        picture: Option<PagePicture>,
    },
    /// What is not committed in the session's repository, which the phone
    /// asked for with `FromPhone::Changes`.
    Changes(Box<Changes>),
    /// The session's subagents, which the phone asked for with
    /// `FromPhone::Agents`: each under the one that started it.
    Agents {
        session: String,
        agents: Vec<AgentRow>,
    },
    /// The session's terminals, which the phone asked for with
    /// `FromPhone::Terminals`.
    Terminals {
        session: String,
        terminals: Vec<TerminalRow>,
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
    /// Something the phone asked for is done, in words.
    Done { text: String },
}

/// A picture a page shows in place of text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagePicture {
    pub entry: u64,
    #[serde(flatten)]
    pub info: PictureInfo,
}

#[cfg(test)]
mod tests;
