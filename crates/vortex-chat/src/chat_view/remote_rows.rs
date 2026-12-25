//! The transcript as a paired phone shows it: plain rows, each cut to a look,
//! and the whole of one when the phone asks for it.

use std::fmt::Write as _;

use vortex_agent::ToolCall;

use super::ChatView;
use crate::{
    decided,
    edit_diff::{self, EditDiff},
    entry_view::links::Answer,
    failure, tool_format,
    transcript::{Entry, Tone, ToolResult},
};

mod output;

use output::{around, start};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    User,
    Agent,
    Tool,
    Notice,
    /// A subagent the main agent started, as one row.
    Subagent,
    /// A thought: what the desktop's line says of it, and its summary.
    Thought,
}

/// How a tool or a notice went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStatus {
    /// A tool still running.
    Pending,
    Ok,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    pub kind: RowKind,
    pub text: String,
    /// For a tool call: what it was given and what came of it, cut short.
    pub detail: String,
    /// Whether [`ChatView::remote_row_page`] has more of it.
    pub cut: bool,
    /// Whether `detail` holds the lines an edit changes, marked.
    pub edit: bool,
    /// The project's files the text names, as it names them; for an edit
    /// the file it changes.
    pub files: Vec<String>,
    pub status: Option<RowStatus>,
    /// The pictures of the row, as `(media type, bytes)`.
    pub pictures: Vec<(String, u64)>,
    /// When the message was sent or written, in milliseconds since the epoch,
    /// for the user's and the agent's texts that are dated.
    pub at: Option<u64>,
}

/// The pictures a row shows: those a user attached, a tool's result, and
/// those the agent's text names.
fn entry_pictures<'a>(entry: &'a Entry, answer: Option<&'a Answer>) -> &'a [vortex_agent::Picture] {
    match entry {
        Entry::User(message) => &message.pictures,
        Entry::Tool {
            result: Some(result),
            ..
        } => &result.pictures,
        _ => answer.map_or(&[], |answer| &answer.pictures),
    }
}

/// When a message was sent or written.
pub(super) fn entry_time(entry: &Entry) -> Option<u64> {
    let at = match entry {
        Entry::User(message) => message.sent_at,
        Entry::Text { at, .. } => *at,
        _ => None,
    }?;
    let since = at.duration_since(std::time::UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// How much of a call a phone is told.
#[derive(Clone, Copy)]
struct Limits {
    /// Of a terminal's command, whole lines of it.
    command: usize,
    /// Of the lines an edit changes.
    edit: usize,
    result: usize,
}

const ROW: Limits = Limits {
    command: 1_200,
    edit: 1_200,
    result: 1_200,
};
/// More than a page the phone is sent keeps, which says itself where it ends.
const PAGE: Limits = Limits {
    command: 64 * 1024,
    edit: 64 * 1024,
    result: 1024 * 1024,
};

/// A call as a phone is told of it.
#[derive(Default)]
struct Told {
    text: String,
    cut: bool,
    edit: bool,
}

/// What a row says beside who it is of.
struct Said {
    kind: RowKind,
    text: String,
    told: Told,
    status: Option<RowStatus>,
}

impl Said {
    fn new(kind: RowKind, text: String) -> Self {
        Self {
            kind,
            text,
            told: Told::default(),
            status: None,
        }
    }

    fn detail(mut self, text: String) -> Self {
        self.told.text = text;
        self
    }

    fn status(mut self, status: Option<RowStatus>) -> Self {
        self.status = status;
        self
    }
}

impl ChatView {
    /// The rows a phone shows: what the user and the agent said, the tools
    /// used, the subagents, the thoughts and the notices. A thought is its
    /// line as the desktop words it, with its summary to open.
    #[must_use]
    pub fn remote_rows(&self) -> Vec<Row> {
        (0..self.transcript.len())
            .filter_map(|index| self.transcript.entry(index))
            .filter_map(|(id, entry)| {
                let said = self.said(id, entry)?;
                let answer = self.written(id, entry);
                let answer = answer.as_deref();
                let pictures = entry_pictures(entry, answer).iter();
                // An edit's detail starts with the file.
                let edited = said.told.text.lines().next().filter(|_| said.told.edit);
                let files = match edited {
                    Some(file) => vec![file.to_owned()],
                    None => answer.map_or_default(|answer| answer.files.clone()),
                };
                Some(Row {
                    at: entry_time(entry),
                    id,
                    kind: said.kind,
                    text: said.text,
                    detail: said.told.text,
                    cut: said.told.cut,
                    edit: said.told.edit,
                    files,
                    status: said.status,
                    pictures: pictures
                        .map(|picture| (picture.media_type.clone(), picture.data.len() as u64))
                        .collect(),
                })
            })
            .collect()
    }

    fn said(&self, id: u64, entry: &Entry) -> Option<Said> {
        Some(match entry {
            Entry::User(message) => Said::new(RowKind::User, message.text.clone()),
            Entry::Text { text, .. } => Said::new(RowKind::Agent, text.clone()),
            Entry::Tool { call, result } => Said {
                kind: RowKind::Tool,
                text: tool_format::title(&call.name),
                told: self.tool_detail(call, result.as_ref(), ROW),
                status: Some(match result {
                    None => RowStatus::Pending,
                    Some(result) if result.is_error => RowStatus::Error,
                    Some(_) => RowStatus::Ok,
                }),
            },
            Entry::Notice { text, tone } => {
                let (text, detail) = self.remote_notice(text, *tone);
                let status = tone.is_error().then_some(RowStatus::Error);
                Said::new(RowKind::Notice, text)
                    .detail(detail)
                    .status(status)
            }
            Entry::Subagent => {
                let agents = self.transcript.subagents();
                let (text, detail, status) =
                    super::remote_agents::row(agents.get(id)?, agents, &self.cwd);
                Said::new(RowKind::Subagent, text)
                    .detail(detail)
                    .status(Some(status))
            }
            Entry::Thinking {
                text, tokens, took, ..
            } => {
                let label = crate::entry_view::thinking::label(*tokens, *took);
                Said::new(RowKind::Thought, label).detail(text.trim().to_owned())
            }
        })
    }

    /// The whole of row `id`, for a phone that was sent the start of it: its
    /// title and text. `None` when the chat no longer has it.
    #[must_use]
    pub fn remote_row_page(&self, id: u64) -> Option<(String, String)> {
        let entry = self.entry_of(id)?;
        if let Entry::Tool { call, result } = entry {
            let told = self.tool_detail(call, result.as_ref(), PAGE);
            return Some((tool_format::title(&call.name), told.text));
        }
        let said = self.said(id, entry)?;
        let whole = if said.told.text.is_empty() {
            said.text
        } else {
            said.told.text
        };
        Some((String::new(), whole))
    }

    fn entry_of(&self, id: u64) -> Option<&Entry> {
        (0..self.transcript.len())
            .filter_map(|at| self.transcript.entry(at))
            .find_map(|(entry_id, entry)| (entry_id == id).then_some(entry))
    }

    /// A notice as the phone tells it, and the agent's own words behind it.
    fn remote_notice(&self, text: &str, tone: Tone) -> (String, String) {
        let agent = crate::agent_title(self.agent_name());
        let short = match tone {
            Tone::Plain | Tone::Warning | Tone::Stopped => None,
            Tone::Error => failure::sentence(text),
            Tone::Failure => failure::of_turn(text, agent),
        };
        let signed_out = tone == Tone::Failure && failure::kind(text) == failure::Kind::SignedOut;
        match short {
            // A phone has no page to sign in on.
            Some(short) if signed_out => (
                format!("{short} Sign in on your computer, in Vortex."),
                text.to_owned(),
            ),
            Some(short) => (short, text.to_owned()),
            None => (text.to_owned(), String::new()),
        }
    }

    /// Picture `index` of row `id`, for the phone: its type and file.
    #[must_use]
    pub fn remote_picture(&self, id: u64, index: usize) -> Option<(String, std::sync::Arc<[u8]>)> {
        let entry = self.entry_of(id)?;
        let answer = self.written(id, entry);
        let picture = entry_pictures(entry, answer.as_deref()).get(index)?;
        Some((picture.media_type.clone(), picture.data.clone()))
    }

    /// What the call was given, then what came of it.
    fn tool_detail(&self, call: &ToolCall, result: Option<&ToolResult>, most: Limits) -> Told {
        let command = tool_format::whole_command(call, most.command);
        let runs = command.is_some();
        let mut told = command.map_or_else(
            || self.call_detail(call, result, most.edit),
            |text| Told {
                cut: text.ends_with('…'),
                text,
                edit: false,
            },
        );
        let Some(result) = result.filter(|result| !result.output.is_empty()) else {
            return told;
        };
        let output = decided::readable(call, &result.output);
        let output = output.as_deref().unwrap_or(&result.output);
        let screen = tool_format::terminal_screen(&call.name, output);
        let output = screen.as_ref().map_or(output, |screen| screen.text);
        let (shown, cut) = if runs || result.is_error {
            around(output, most.result)
        } else {
            start(output, most.result)
        };
        let label = if result.is_error { "Error" } else { "Result" };
        let _ = write!(told.text, "\n\n{label}:\n{shown}");
        told.cut |= cut;
        told
    }

    /// What a call that is no command works on, with the lines it changes
    /// there if it edits.
    fn call_detail(&self, call: &ToolCall, result: Option<&ToolResult>, most: usize) -> Told {
        // What a tool that ran reports is at hand; comparing the texts of
        // every edit again on each update would not be.
        let patch = result.map_or(&[][..], |result| result.patch.as_slice());
        let lines = edit_diff::marked_patch(patch, most)
            .or_else(|| EditDiff::of(&call.name, &call.input)?.marked(most));
        let output = result.filter(|result| !result.is_error);
        let output = output.map(|result| result.output.as_str());
        let detail = tool_format::told(call, output, &self.cwd);
        match lines {
            Some(lines) => Told {
                cut: edit_diff::is_cut(&lines),
                text: format!("{detail}\n{lines}"),
                edit: true,
            },
            None => Told {
                text: detail,
                ..Told::default()
            },
        }
    }
}
