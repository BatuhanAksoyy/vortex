//! Which harness deletes conversations left unused, after how long, and
//! having it keep them longer.

use std::time::{Duration, SystemTime};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        notification::Notification,
    },
};
use vortex_agent::{Lifespan, PastSession};
use vortex_chat::scale::ScaledText as _;

use super::ConversationPicker;

const DAY: Duration = Duration::from_hours(24);
/// What "Keep for a Year" sets. A harness that keeps them this long needs no
/// word about it.
const A_YEAR: u64 = 365;
/// From how many days before its end a conversation says so.
const LAST_DAYS: u64 = 7;

/// A harness and how long it keeps a conversation.
pub(super) struct Of {
    agent: &'static str,
    keeps: Lifespan,
}

impl ConversationPicker {
    /// Asks the harnesses that have conversations here.
    pub(super) fn read_lifespans(&self, cx: &mut Context<Self>) {
        let sessions = self.sessions.read(cx).sessions();
        let backends = self.backends.iter().flat_map(vortex_chat::Backends::iter);
        let asked: Vec<_> = backends
            .filter(|backend| sessions.iter().any(|it| it.agent == backend.name()))
            .map(|backend| (backend.name(), backend.session_lifespan(&self.project)))
            .collect();
        for (agent, asked) in asked {
            let read = cx.background_spawn(asked);
            cx.spawn(async move |this, cx| {
                let read = read.await;
                let _ = this.update(cx, |this, cx| this.keeps(agent, read, cx));
            })
            .detach();
        }
    }

    fn keeps(
        &mut self,
        agent: &'static str,
        read: anyhow::Result<Option<Lifespan>>,
        cx: &mut Context<Self>,
    ) {
        match read {
            Ok(keeps) => self
                .lifespans
                .extend(keeps.map(|keeps| Of { agent, keeps })),
            Err(error) => {
                log::info!("cannot tell how long {agent} keeps conversations: {error:#}");
            }
        }
        cx.notify();
    }

    /// Those that delete conversations soon enough to say so.
    fn short(&self) -> impl Iterator<Item = &Of> {
        let lifespans = self.lifespans.iter();
        lifespans.filter(|of| (1..A_YEAR).contains(&of.keeps.days))
    }

    /// Says of a conversation that is soon deleted when it is.
    pub(super) fn leaving(&self, session: &PastSession, now: SystemTime) -> Option<String> {
        let of = self.short().find(|of| of.agent == session.agent)?;
        left(session.updated_at, now, of.keeps.days)
    }

    pub(super) fn lifespan_notes(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme();
        let notes = self.short().map(|of| {
            let (agent, days) = (of.agent, of.keeps.days);
            let said = format!(
                "{} deletes conversations not used for {}.",
                vortex_chat::agent_title(agent),
                in_days(days)
            );
            let longer = of.keeps.setting.as_ref().map(|_| Self::longer(agent, cx));
            h_flex()
                .id("conversations-lifespan")
                .test_support()
                .aria_label(SharedString::from(said.clone()))
                .flex_none()
                .gap_2()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(theme.border)
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(said)
                .children(longer)
                .into_any_element()
        });
        notes.collect()
    }

    fn longer(agent: &'static str, cx: &Context<Self>) -> Button {
        Button::new("conversations-keep")
            .ghost()
            .xsmall()
            .label("Keep for a Year")
            .on_click(cx.listener(move |this, _, window, cx| this.keep_longer(agent, window, cx)))
    }

    fn keep_longer(&self, agent: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let mut of = self.short();
        let setting = of.find(|of| of.agent == agent);
        let setting = setting.and_then(|of| of.keeps.setting.clone());
        let Some((backends, key)) = self.backends.as_ref().zip(setting) else {
            return;
        };
        let year = Some(A_YEAR.into());
        let set = backends
            .get(agent)
            .set_harness_setting(&self.project, key, year);
        let set = cx.background_spawn(set);
        cx.spawn_in(window, async move |this, cx| {
            let result = set.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.kept_longer(agent, result, window, cx);
            });
        })
        .detach();
    }

    fn kept_longer(
        &mut self,
        agent: &str,
        result: anyhow::Result<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let harness = vortex_chat::agent_title(agent);
        let note = match result {
            Ok(()) => {
                let mut lifespans = self.lifespans.iter_mut();
                if let Some(of) = lifespans.find(|of| of.agent == agent) {
                    of.keeps.days = A_YEAR;
                }
                Notification::success(format!(
                    "{harness} now keeps conversations for a year. Settings has it under \
                     {harness}."
                ))
            }
            Err(error) => Notification::error(format!("Not changed: {error:#}")),
        };
        window.push_notification(note, cx);
        cx.notify();
    }
}

/// When a conversation last used at `used` is deleted, in its last days.
fn left(used: SystemTime, now: SystemTime, days: u64) -> Option<String> {
    let unused = now.duration_since(used).unwrap_or_default().as_secs() / DAY.as_secs();
    match days.saturating_sub(unused) {
        0 => Some("Deleted soon".to_owned()),
        left if left <= LAST_DAYS.min(days / 2) => Some(format!("Deleted in {}", in_days(left))),
        _ => None,
    }
}

fn in_days(days: u64) -> String {
    if days == 1 {
        "1 day".to_owned()
    } else {
        format!("{days} days")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_says_in_its_last_days_when_it_is_deleted() {
        let now = SystemTime::UNIX_EPOCH + 400 * DAY;
        let after = |days, lifespan| left(now - days * DAY, now, lifespan);
        assert_eq!(after(22, 30), None);
        assert_eq!(after(23, 30).as_deref(), Some("Deleted in 7 days"));
        assert_eq!(after(29, 30).as_deref(), Some("Deleted in 1 day"));
        assert_eq!(after(31, 30).as_deref(), Some("Deleted soon"));
        assert_eq!(after(1, 5), None, "not from the start of a short one");
    }
}
