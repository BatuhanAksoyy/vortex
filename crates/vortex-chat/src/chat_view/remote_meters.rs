//! The chat's meters as a paired phone shows them, in the words of the
//! desktop's panels: the plan's usage, the context window, the tokens spent,
//! the prompt cache and the subagents.

use std::time::SystemTime;

use gpui_kit::{App, Entity, EntityId};
use vortex_agent::UsageWindow;

use super::{ChatView, header};
use crate::{agent_state::tokens, clock, subagent_view};

/// How many subagents a phone is told of one by one.
const SUBAGENT_NOTES: usize = 8;

/// One meter: a name, its figure, how full it is when it fills, and lines
/// that say more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteMeter {
    pub name: String,
    pub value: String,
    pub percent: Option<u8>,
    pub notes: Vec<String>,
}

impl ChatView {
    /// What the desktop's usage, context, tokens, cache and subagent
    /// buttons say, for the chat `chat` (this view's entity).
    #[must_use]
    pub fn remote_meters(&self, chat: EntityId, cx: &App) -> Vec<RemoteMeter> {
        let now = SystemTime::now();
        let usage = self.agent.usage();
        let share = crate::usage_share::share(cx, &self.share_key(), chat);
        let mut meters: Vec<RemoteMeter> = [
            usage
                .session
                .map(|window| window_meter("Current session", window, share, now)),
            usage
                .weekly
                .map(|window| window_meter(header::long_name(&usage), window, None, now)),
            self.phone_context(),
            self.phone_tokens(),
        ]
        .into_iter()
        .flatten()
        .collect();
        meters.extend(super::cache_panel::phone_meter(
            self.agent.prompt_cache(),
            now,
        ));
        meters.extend(self.phone_agents());
        meters.extend(
            self.process_meter
                .as_ref()
                .and_then(|meter| meter.read(cx).remote_meter(cx)),
        );
        meters
    }

    /// The button that reads this chat's processes, which a phone's hub
    /// watches to know a new reading is worth telling.
    #[must_use]
    pub fn process_meter(&self) -> Option<&Entity<crate::processes::ProcessMeter>> {
        self.process_meter.as_ref()
    }

    fn phone_context(&self) -> Option<RemoteMeter> {
        let percent = self.agent.context_percent()?;
        let usage = self.agent.context()?;
        Some(RemoteMeter {
            name: "Context window".to_owned(),
            value: format!(
                "{} of {}",
                tokens(usage.used_tokens),
                tokens(usage.max_tokens)
            ),
            percent: Some(u8::try_from(percent.min(100)).unwrap_or(100)),
            notes: Vec::new(),
        })
    }

    fn phone_tokens(&self) -> Option<RemoteMeter> {
        let spent = self.agent.spent()?;
        let cache = self.agent.prompt_cache();
        let mut notes = vec![
            format!("{} new, not from the cache", tokens(spent.fresh())),
            format!("{} read from cache", tokens(spent.cached)),
        ];
        if let Some(average) = cache.average_prompt() {
            let requests = cache.requests();
            let noun = if requests == 1 { "request" } else { "requests" };
            notes.push(format!(
                "{requests} {noun}, each sending about {} of prompt",
                tokens(average)
            ));
        }
        Some(RemoteMeter {
            name: "Tokens spent".to_owned(),
            value: tokens(spent.total()),
            percent: None,
            notes,
        })
    }

    fn phone_agents(&self) -> Option<RemoteMeter> {
        let agents = self.transcript.subagents();
        let total = agents.len();
        // The latest first: what a person asks after is what just started.
        // The cap keeps a long run of them from making every resend large.
        let notes = agents
            .iter()
            .rev()
            .take(SUBAGENT_NOTES)
            .map(|agent| {
                let status = subagent_view::status(agent);
                if agent.description.is_empty() {
                    status
                } else {
                    format!("{} — {status}", agent.description)
                }
            })
            .collect();
        (total > 0).then(|| RemoteMeter {
            name: "Subagents".to_owned(),
            value: format!("{} running of {total}", agents.running()),
            percent: None,
            notes,
        })
    }
}

/// A window of the plan, as the usage panel's row says it.
pub(super) fn window_meter(
    name: &str,
    window: UsageWindow,
    here: Option<u8>,
    now: SystemTime,
) -> RemoteMeter {
    let here = here.map(|here| here.min(window.percent));
    let notes = here
        .map(|here| {
            let elsewhere = window.percent - here;
            format!("About {here}% in this chat, {elsewhere}% elsewhere")
        })
        .into_iter()
        .chain(
            window
                .resets_at
                .map(|at| format!("Resets {}", clock::reset_label(at, now))),
        )
        .collect();
    RemoteMeter {
        name: name.to_owned(),
        value: format!("{}% used", window.percent),
        percent: Some(window.percent.min(100)),
        notes,
    }
}
