//! The chat's meters as a paired phone shows them, in the words of the
//! desktop's panels: the plan's usage, the context window, the tokens spent,
//! the prompt cache and the subagents.

use std::time::SystemTime;

use gpui_kit::{App, Entity, EntityId};
use vortex_agent::Usage;

use super::ChatView;
use crate::{agent_state::tokens, clock, plan_limits::PlanLimit, subagent_view};

/// How many subagents a phone is told of one by one.
const SUBAGENT_NOTES: usize = 8;

/// One meter: a name, its figure, how full it is when it fills, and lines
/// that say more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteMeter {
    pub name: String,
    /// What it is called where that is not `name`.
    pub title: Option<String>,
    pub value: String,
    pub percent: Option<u8>,
    pub notes: Vec<String>,
    /// When it starts over, for a phone to say how long that is.
    pub resets_at: Option<SystemTime>,
}

impl ChatView {
    /// What the desktop's usage, context, tokens, cache and subagent
    /// buttons say, for the chat `chat` (this view's entity).
    #[must_use]
    pub fn remote_meters(&self, chat: EntityId, cx: &App) -> Vec<RemoteMeter> {
        let now = SystemTime::now();
        let usage = self.agent.usage();
        let share = crate::usage_share::share(cx, &self.share_key(), chat);
        let mut meters = limit_meters(&usage, share, now);
        meters.extend(self.phone_steps());
        meters.extend(self.phone_context());
        meters.extend(self.phone_tokens());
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
            ..RemoteMeter::default()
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
            notes,
            ..RemoteMeter::default()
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
            notes,
            ..RemoteMeter::default()
        })
    }
}

/// The plan's limits as the usage panel's rows say them; `here` is this
/// chat's part of the five-hour one.
pub(super) fn limit_meters(usage: &Usage, here: Option<u8>, now: SystemTime) -> Vec<RemoteMeter> {
    let session = usage.session.is_some().then_some("Current session");
    let long = usage.weekly.map(|_| match usage.long_window_days {
        None => "Weekly",
        Some(28..=31) => "Monthly",
        Some(_) => "Long",
    });
    [session, long]
        .into_iter()
        .flatten()
        .zip(PlanLimit::all(usage))
        .map(|(name, limit)| {
            let here = here.filter(|_| name == "Current session");
            limit_meter(name, limit, here, now)
        })
        .collect()
}

/// `name` is what a phone whose page is older than Vortex knows the limit
/// by, and `title` what it is called.
fn limit_meter(name: &str, limit: PlanLimit, here: Option<u8>, now: SystemTime) -> RemoteMeter {
    let title = Some(limit.name());
    let resets_at = limit.window.resets_at;
    if limit.window.is_over(now) {
        return RemoteMeter {
            name: name.to_owned(),
            title,
            value: "Started over".to_owned(),
            percent: None,
            notes: limit.resets(now).into_iter().collect(),
            resets_at: None,
        };
    }
    let used = limit.percent();
    let split = here.map(|here| here.min(used)).map(|here| {
        let elsewhere = used - here;
        format!("About {here}% in this session, {elsewhere}% elsewhere")
    });
    let pace = limit.runs_out(now).map(|at| {
        format!(
            "At this pace it runs out around {}.",
            clock::around(at, now)
        )
    });
    let resets = resets_at.map(|at| format!("Resets {}", clock::reset_label(at, now)));
    RemoteMeter {
        name: name.to_owned(),
        title,
        value: format!("{used}% used"),
        percent: Some(used),
        notes: pace.into_iter().chain(split).chain(resets).collect(),
        resets_at,
    }
}
