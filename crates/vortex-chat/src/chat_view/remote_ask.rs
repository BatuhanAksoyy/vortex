//! What a paired phone is asked, in the words of the desktop's card, and its
//! answer.

use gpui_kit::{Context, Window};
use vortex_agent::{Decision, PermissionMode, PermissionRequest, Remember, RuleScope};

use super::ChatView;
use crate::{permission_prompt, tool_format};

/// How much of an edit a permission request shows on the phone, which is
/// all its user sees of what they allow.
const ASKED_EDIT_CHARS: usize = 16_000;

/// Starts the request id of a question about a site, which the agent did
/// not ask: its browser did.
const SITE_REQUEST: &str = "site:";

/// A request the agent waits on, worded as the prompt on the desktop is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub request: String,
    pub title: String,
    pub detail: String,
    /// Whether `detail` is a file's path and the lines an edit changes in it.
    pub edit: bool,
    /// Set when the agent asks questions rather than for permission.
    pub questions: Vec<super::remote_controls::RemoteQuestion>,
    /// The answer that holds for the rest of the session, and what it would
    /// let through; `None` when the desktop's card has none.
    pub lasting: Option<(String, String)>,
    /// Whether the agent is told why, when the answer is no.
    pub note: bool,
}

/// A phone's answer to a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteAnswer {
    Once,
    /// For the rest of the session, where the request offered it.
    Session,
    /// Not allowed, and what the agent is told instead.
    No(Option<String>),
}

/// The answer of the desktop's card that lasts as long as the session. A rule
/// that outlives it is kept to the computer.
fn lasting(request: &PermissionRequest) -> Option<(String, String)> {
    let words = |label: &str, allows: String| Some((label.to_owned(), allows));
    if request.is_plan() {
        return words("Allow, and don't ask about edits", String::new());
    }
    match request.remember.as_ref()? {
        Remember::Rules(rules) => {
            let command = request.input.get("command");
            let command = command.and_then(serde_json::Value::as_str);
            let allowed = permission_prompt::allowed(rules, command);
            words(
                "Allow for this session",
                format!("For this session, it also allows {allowed}."),
            )
        }
        Remember::Session => words("Allow for this session", String::new()),
        Remember::AcceptEdits => words("Accept all edits in this session", String::new()),
        Remember::RulesEverywhere(_) | Remember::ProjectRule => None,
    }
}

impl ChatView {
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
                 what you are signed in to there, until this session is closed."
            ),
            ..Ask::default()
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
                questions: super::remote_controls::questions(request),
                ..Ask::default()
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
            lasting: lasting(request),
            note: true,
        })
    }

    /// Whether the agent waits for an answer to something.
    #[must_use]
    pub fn remote_asking(&self) -> bool {
        self.transcript.pending_permission().is_some() || self.site_ask.is_some()
    }

    /// Answers `request` for the phone, if it is the one still asked: once
    /// or for the session, never a rule that outlives it.
    pub fn remote_answer(
        &mut self,
        request: &str,
        answer: RemoteAnswer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Questions are answered with `remote_answer_questions`; allowing one
        // would answer it with nothing.
        let asked = self
            .remote_ask()
            .filter(|ask| ask.request == request && ask.questions.is_empty());
        let Some(asked) = asked.filter(|_| !self.remote_asks_site(request)) else {
            return;
        };
        let plan = self.transcript.pending_permission();
        if plan.is_some_and(PermissionRequest::is_plan) && !matches!(answer, RemoteAnswer::No(_)) {
            let mode = match answer {
                RemoteAnswer::Session => self.agent.unasked_after_plan(),
                _ => PermissionMode::AskBeforeEdits,
            };
            self.agree_to_plan(request, mode, window, cx);
            return;
        }
        let decision = match answer {
            RemoteAnswer::Session if asked.lasting.is_some() => {
                Decision::AllowAlways(RuleScope::Session)
            }
            RemoteAnswer::Once | RemoteAnswer::Session => Decision::Allow,
            RemoteAnswer::No(feedback) => Decision::Deny { feedback },
        };
        self.answer(request, decision, window, cx);
    }
}
