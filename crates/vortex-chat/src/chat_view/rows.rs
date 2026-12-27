//! Keeping the list's rows in step with the transcript, and the row under
//! them that says the agent works.

use gpui_kit::{
    AsyncApp, Context, Task, WeakEntity, component::message_scroller::MessageScrollerState,
};

use super::ChatView;
use crate::{
    spinner,
    transcript::{Change, Status},
};

/// The row that says the agent works, as it turns.
#[derive(Default)]
pub(super) struct Spinner {
    pub(super) frame: usize,
    turning: Option<Task<()>>,
}

impl ChatView {
    /// Shows the pinned message in full, or in one line again.
    pub(super) fn toggle_pinned_text(&mut self, id: u64, cx: &mut Context<Self>) {
        self.geometry.toggle_expanded(id);
        cx.notify();
    }

    pub fn toggle_expanded(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.toggled.remove(&id) {
            self.toggled.insert(id);
        }
        self.scroller.update(cx, MessageScrollerState::remeasure);
        self.refresh_find(false, cx);
    }

    pub(super) fn apply_change(&mut self, change: Change, cx: &mut Context<Self>) {
        let len = self.transcript.len();
        // One more lookup done may fold those before it.
        let folds = change.updated.and_then(|index| self.lookup_run(index));
        self.scroller.update(cx, |scroller, cx| {
            if let Some(index) = change.updated {
                let rows = folds.unwrap_or(index..index + 1);
                scroller.remeasure_items(rows, cx);
            }
            if change.appended > 0 {
                let tail = len - change.appended;
                scroller.splice(tail..tail, change.appended, cx);
            }
        });
        self.sync_spinner(cx);
        self.refresh_find(false, cx);
        cx.notify();
    }

    fn next_spinner_frame(&mut self, cx: &mut Context<Self>) {
        // Still while the agent only waits for an answer, and where the
        // interface is to keep still.
        if !self.remote_asking() && !cx.reduce_motion() {
            self.spinner.frame += 1;
            cx.notify();
        }
    }

    /// Runs the spinner's frame timer while a turn is in progress.
    pub(super) fn sync_spinner(&mut self, cx: &mut Context<Self>) {
        let running = self.status() == Status::Running;
        if running == self.spinner.turning.is_some() {
            return;
        }
        let tail = self.transcript.len();
        self.scroller.update(cx, |scroller, cx| {
            scroller.remeasure_items(tail..tail + 1, cx)
        });
        self.spinner.turning = running.then(|| cx.spawn(Self::animate_spinner));
    }

    async fn animate_spinner(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let mut alive = true;
        while alive {
            cx.background_executor().timer(spinner::FRAME).await;
            alive = this.update(cx, Self::next_spinner_frame).is_ok();
        }
    }
}
