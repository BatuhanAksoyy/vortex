//! Compacting a long conversation while nobody uses it. Claude Code does this
//! on its own in the terminal, shortly before the prompt cache expires: the
//! next message after that would send the whole context at full price, and a
//! compacted one is far smaller. Headless it leaves the deciding to the host,
//! which is this.

use std::time::{Duration, SystemTime};

use gpui_kit::{Context, Task, Window};
use vortex_agent::Message;

use super::ChatView;
use crate::transcript::Status;

/// The cache lifetime Claude Code's own idle compaction needs; a shorter
/// one expires too soon to be worth a summary.
const CACHE_LIFE: Duration = Duration::from_hours(1);
/// A smaller conversation costs little to send again.
const MIN_TOKENS: u64 = 200_000;

#[derive(Default)]
pub(super) struct IdleCompact {
    timer: Option<Task<()>>,
}

impl ChatView {
    /// Waits until the cache is nearly out of time, starting over each time a
    /// turn ends.
    pub(super) fn watch_for_idle_compact(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.idle_compact.timer = self.idle_compaction_wait().map(|wait| {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update_in(cx, Self::compact_if_idle);
            })
        });
    }

    /// How long until nine tenths of the cache's life are gone, if the cache
    /// is one worth waiting for and has that long left.
    fn idle_compaction_wait(&self) -> Option<Duration> {
        let cache = self.agent.prompt_cache();
        if cache.kept_for()? != CACHE_LIFE || !self.long_enough_to_compact() {
            return None;
        }
        let at = cache.warm_until()? - CACHE_LIFE / 10;
        at.duration_since(SystemTime::now()).ok()
    }

    fn long_enough_to_compact(&self) -> bool {
        self.agent
            .prompt_cache()
            .last()
            .is_some_and(|tokens| tokens.cached + tokens.written + tokens.uncached >= MIN_TOKENS)
    }

    fn compact_if_idle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A timer that slept with the computer fires late, when the cache is
        // gone and a summary costs as much as the next message would.
        let warm = self
            .agent
            .prompt_cache()
            .warm_until()
            .is_some_and(|until| until > SystemTime::now());
        if warm && self.status() == Status::Idle && self.long_enough_to_compact() {
            self.transcript.expect_idle_compaction(true);
            let sent = self.submit(Message::from("/compact".to_owned()), window, cx);
            self.transcript.expect_idle_compaction(sent);
        }
    }
}
