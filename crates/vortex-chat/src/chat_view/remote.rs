//! What a paired phone may see of the chat and do with it: the transcript
//! as plain rows, the permission question, and its answer.

use std::fmt::Write as _;

use gpui_kit::{Context, Window};
use vortex_agent::{Decision, Message};

use super::ChatView;
use crate::{
    decided,
    edit_diff::{self, EditDiff},
    entry_view::links::Answer,
    failure, permission_prompt, slash, tool_format,
    transcript::{Entry, Status, Tone, ToolResult},
};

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
    pub status: Option<RowStatus>,
    /// The pictures of the row, as `(media type, bytes)`.
    pub pictures: Vec<(String, u64)>,
    /// When the message was sent or written, in milliseconds since the epoch,
    /// for the user's and the agent's texts that are dated.
    pub at: Option<u64>,
}

/// What a phone lists a chat by, beside its title.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub harness: String,
    pub model: String,
    pub account: String,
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
fn entry_time(entry: &Entry) -> Option<u64> {
    let at = match entry {
        Entry::User(message) => message.sent_at,
        Entry::Text { at, .. } => *at,
        _ => None,
    }?;
    let since = at.duration_since(std::time::UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// How much of a tool's result goes to the phone.
const RESULT_CHARS: usize = 1_200;
/// How much of a terminal's command goes to the phone, whole lines of it.
const COMMAND_CHARS: usize = 1_200;

/// How much of a file tool's edit goes to the phone in a row.
const ROW_EDIT_CHARS: usize = 1_200;
/// How much of an edit a permission request shows on the phone, which is
/// all its user sees of what they allow.
const ASKED_EDIT_CHARS: usize = 16_000;

/// Starts the request id of a question about a site, which the agent did
/// not ask: its browser did.
const SITE_REQUEST: &str = "site:";

/// A request the agent waits on, worded as the prompt on the desktop is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub request: String,
    pub title: String,
    pub detail: String,
    /// Whether `detail` is a file's path and the lines an edit changes in it.
    pub edit: bool,
    /// Set when the agent asks questions rather than for permission.
    pub questions: Vec<super::remote_controls::RemoteQuestion>,
}

/// The lines the call changes, by what it was given.
fn edit_lines(tool: &str, input: &serde_json::Value, limit: usize) -> Option<String> {
    EditDiff::of(tool, input)?.marked(limit)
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
                let (kind, text, detail, status) = match entry {
                    Entry::User(message) => {
                        (RowKind::User, message.text.clone(), String::new(), None)
                    }
                    Entry::Text { text, .. } => (RowKind::Agent, text.clone(), String::new(), None),
                    Entry::Tool { call, result } => (
                        RowKind::Tool,
                        tool_format::title(&call.name),
                        self.tool_detail(call, result.as_ref()),
                        Some(match result {
                            None => RowStatus::Pending,
                            Some(result) if result.is_error => RowStatus::Error,
                            Some(_) => RowStatus::Ok,
                        }),
                    ),
                    Entry::Notice { text, tone } => {
                        let (text, detail) = self.remote_notice(text, *tone);
                        let status = tone.is_error().then_some(RowStatus::Error);
                        (RowKind::Notice, text, detail, status)
                    }
                    Entry::Subagent => {
                        let agents = self.transcript.subagents();
                        let (text, detail, status) =
                            super::remote_agents::row(agents.get(id)?, agents, &self.cwd);
                        (RowKind::Subagent, text, detail, Some(status))
                    }
                    Entry::Thinking {
                        text, tokens, took, ..
                    } => (
                        RowKind::Thought,
                        crate::entry_view::thinking::label(*tokens, *took),
                        text.trim().to_owned(),
                        None,
                    ),
                };
                Some(Row {
                    at: entry_time(entry),
                    id,
                    kind,
                    text,
                    detail,
                    status,
                    pictures: entry_pictures(entry, self.written(id, entry).as_deref())
                        .iter()
                        .map(|picture| (picture.media_type.clone(), picture.data.len() as u64))
                        .collect(),
                })
            })
            .collect()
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
        let entry = (0..self.transcript.len())
            .filter_map(|at| self.transcript.entry(at))
            .find_map(|(entry_id, entry)| (entry_id == id).then_some(entry))?;
        let answer = self.written(id, entry);
        let picture = entry_pictures(entry, answer.as_deref()).get(index)?;
        Some((picture.media_type.clone(), picture.data.clone()))
    }

    /// How much there is to see: rows, which changes as the chat goes on.
    #[must_use]
    pub fn remote_len(&self) -> usize {
        self.transcript.len()
    }

    /// What a call works on, with the lines it changes there if it edits.
    fn detail_with(
        &self,
        call: &vortex_agent::ToolCall,
        result: Option<&ToolResult>,
        lines: Option<String>,
    ) -> String {
        let output = result.filter(|result| !result.is_error);
        let output = output.map(|result| result.output.as_str());
        let detail = tool_format::told(call, output, &self.cwd);
        match lines {
            Some(lines) => format!("{detail}\n{lines}"),
            None => detail,
        }
    }

    /// What the call was given, then what came of it.
    fn tool_detail(&self, call: &vortex_agent::ToolCall, result: Option<&ToolResult>) -> String {
        let mut detail = tool_format::whole_command(call, COMMAND_CHARS).unwrap_or_else(|| {
            // What a tool that ran reports is at hand; comparing the
            // texts of every edit again on each update would not be.
            let patch = result.map_or(&[][..], |result| result.patch.as_slice());
            let lines = edit_diff::marked_patch(patch, ROW_EDIT_CHARS)
                .or_else(|| edit_lines(&call.name, &call.input, ROW_EDIT_CHARS));
            self.detail_with(call, result, lines)
        });
        if let Some(result) = result.filter(|result| !result.output.is_empty()) {
            let output = decided::readable(call, &result.output);
            let output = output.as_deref().unwrap_or(&result.output);
            let shown: String = output.chars().take(RESULT_CHARS).collect();
            let more = if shown.len() < output.len() {
                "…"
            } else {
                ""
            };
            let label = if result.is_error { "Error" } else { "Result" };
            let _ = write!(detail, "\n\n{label}:\n{shown}{more}");
        }
        detail
    }

    /// The harness, model and account the phone lists the chat with.
    #[must_use]
    pub fn remote_facts(&self, cx: &gpui_kit::App) -> Facts {
        Facts {
            harness: crate::agent_title(self.agent_name()).to_owned(),
            model: self
                .agent
                .selected_model()
                .map_or_else(String::new, |model| model.name.clone()),
            account: self
                .account()
                .map_or_else(String::new, |id| self.account_label(id, cx)),
        }
    }

    /// Sets the site the agent's browser waits on the user's leave for, or
    /// none once it is answered.
    pub fn set_site_ask(&mut self, site: Option<String>, cx: &mut Context<Self>) {
        if self.site_ask != site {
            self.site_ask = site;
            cx.notify();
        }
    }

    /// The question about a site, worded as the browser panel words it.
    fn site_question(&self) -> Option<Ask> {
        let site = self.site_ask.as_ref()?;
        let who = self.agent_short_name();
        Some(Ask {
            request: format!("{SITE_REQUEST}{site}"),
            title: format!("Let {who} use {site}?"),
            detail: format!(
                "{who} wants to open and use pages on {site}. It would see \
                 what you are signed in to there, until this chat is closed."
            ),
            edit: false,
            questions: Vec::new(),
        })
    }

    /// Whether `request` is the question about a site, which the browser
    /// answers and not the agent.
    #[must_use]
    pub fn remote_asks_site(&self, request: &str) -> bool {
        self.site_question()
            .is_some_and(|ask| ask.request == request)
            && self.transcript.pending_permission().is_none()
    }

    /// The permission question, or the agent's questions, to answer next.
    #[must_use]
    pub fn remote_ask(&self) -> Option<Ask> {
        let Some(request) = self.transcript.pending_permission() else {
            return self.site_question();
        };
        let agent = self.agent_short_name();
        if !request.questions.is_empty() {
            return Some(Ask {
                request: request.id.clone(),
                title: format!("{agent} has a question"),
                detail: String::new(),
                edit: false,
                questions: super::remote_controls::questions(request),
            });
        }
        let (title, mut detail) = permission_prompt::describe(request, &self.cwd, agent);
        let lines = permission_prompt::change_lines(request, &self.cwd, ASKED_EDIT_CHARS);
        let edit = lines.is_some();
        if detail.is_empty() {
            detail = lines.unwrap_or_else(|| tool_format::detail(&request.input, &self.cwd));
        }
        let title = match self.transcript.asker(request) {
            Some(asker) => format!("{}: {title}", asker.description),
            None => title,
        };
        Some(Ask {
            request: request.id.clone(),
            title,
            detail,
            edit,
            questions: Vec::new(),
        })
    }

    /// Whether the agent waits for an answer to something.
    #[must_use]
    pub fn remote_asking(&self) -> bool {
        self.transcript.pending_permission().is_some() || self.site_ask.is_some()
    }

    /// Whether a turn is running.
    #[must_use]
    pub fn remote_running(&self) -> bool {
        self.status() == Status::Running
    }

    /// Answers `request` for the phone, if it is the one still asked: once
    /// only, never a rule that lasts.
    pub fn remote_answer(
        &mut self,
        request: &str,
        allow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Questions are answered with `remote_answer_questions`; allowing one
        // would answer it with nothing.
        let asked = self
            .remote_ask()
            .is_some_and(|ask| ask.request == request && ask.questions.is_empty());
        if !asked || self.remote_asks_site(request) {
            return;
        }
        let decision = if allow {
            Decision::Allow
        } else {
            Decision::Deny { feedback: None }
        };
        self.answer(request, decision, window, cx);
    }

    /// Sends `message`, written on the phone, as the user's next one, or
    /// runs it as the desktop's composer does when it is a command Vortex
    /// answers itself; `Ok(false)` when it is not sent, `Err` saying why a
    /// command was refused.
    pub fn remote_send(
        &mut self,
        mut message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool, String> {
        if let Some(command) = slash::native(&message.text) {
            return self.remote_native(command, window, cx).map(|()| true);
        }
        if let Some(text) = slash::canonical(&message.text, self.agent.commands()) {
            message.text = text;
        }
        Ok(self.submit(message, window, cx))
    }
}
