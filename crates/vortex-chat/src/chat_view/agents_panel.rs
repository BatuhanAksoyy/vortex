//! The subagents button in the composer strip. It counts the subagents
//! running, with a dot lit while any does, and opens the view that lists them
//! all (`pages` puts it over this chat, or beside it).

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Focusable as _, Window,
    component::{
        ActiveTheme, Disableable as _,
        button::{Button, ButtonVariants},
    },
};

use vortex_agent::SessionCommand;

use super::{
    ChatView,
    agents_dialog::{AgentsDialog, tree},
};
use crate::{
    scale::ScaledButton as _,
    transcript::{EntryId, Status},
};

impl ChatView {
    /// Shown from the start, so the strip does not shift when the first
    /// subagent starts; the count of running ones keeps its width steady.
    pub(super) fn agents_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let agents = self.transcript.subagents();
        let (total, running) = (agents.len(), agents.running());
        let theme = cx.theme();
        let color = if running > 0 {
            theme.success
        } else {
            theme.muted_foreground
        };
        let label = format!("Agents {running}");
        let typed = self.backend.features().extensions;
        Button::new("chat-agents")
            .ghost()
            .control_valued(gpui_kit::assets::IconName::Bot, running.to_string(), label)
            .text_color(color)
            .tooltip(tooltip(running, total, typed))
            .disabled(total == 0 && !typed)
            .on_click(cx.listener(|this, _, window, cx| this.open_agents(None, window, cx)))
    }

    /// Opens the view on subagent `shown`, or the first in its list.
    pub fn open_agents(
        &mut self,
        shown: Option<EntryId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chat = cx.entity();
        let first = || {
            tree::order(self.transcript.subagents(), &[])
                .first()
                .copied()
        };
        let shown = shown.or_else(first);
        let dialog = cx.new(|cx| AgentsDialog::new(&chat, shown, cx));
        if shown.is_none() {
            // Once this chat, which it asks, is let go of.
            let dialog = dialog.clone();
            window.defer(cx, move |_, cx| dialog.update(cx, AgentsDialog::read_types));
        }
        let focus = dialog.read(cx).focus_handle();
        window.focus(&focus, cx);
        self.agents = Some(dialog);
        cx.notify();
    }

    pub fn stop_subagent(&mut self, id: EntryId, cx: &mut Context<Self>) {
        let Some(agent) = self.transcript.subagents().get(id) else {
            return;
        };
        let stop = SessionCommand::StopSubagent(agent.call.id.clone());
        if self.send_command(stop) {
            self.transcript.stop_asked(id);
        }
        cx.notify();
    }

    /// Whether the button stops the session: while a turn runs, and while
    /// only subagents in the background do, until a message is written.
    pub(super) fn can_stop(&self, cx: &Context<Self>) -> bool {
        let empty = !self.has_draft(cx);
        match self.status() {
            Status::Running => true,
            Status::Idle => empty && self.transcript.subagents().running() > 0,
            Status::Ended => false,
        }
    }

    pub(super) fn close_agents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.agents.take().is_some() {
            window.focus(&self.focus_handle(cx), cx);
            cx.notify();
        }
    }

    /// Opens the card of subagent `id`, and those around it, and scrolls to
    /// their row.
    pub(super) fn reveal_subagent(&mut self, id: EntryId, cx: &mut Context<Self>) {
        let path = self.transcript.subagents().path(id);
        let Some(index) = path.first().map(|agent| agent.row) else {
            return;
        };
        self.toggled.extend(path.iter().map(|agent| agent.id));
        self.scroller.update(cx, |scroller, cx| {
            scroller.remeasure(cx);
            scroller.scroll_to_item(index, cx);
        });
        cx.notify();
    }
}

/// How many subagents run, out of all the conversation started.
fn tooltip(running: usize, total: usize, typed: bool) -> String {
    match total {
        0 if typed => "No subagents yet: show their types".to_owned(),
        0 => "No subagents yet".to_owned(),
        1 => format!("Subagents: {running} running of 1"),
        total => format!("Subagents: {running} running of {total}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tooltip_says_how_many_run_of_all() {
        assert_eq!(tooltip(0, 0, false), "No subagents yet");
        assert_eq!(tooltip(0, 0, true), "No subagents yet: show their types");
        assert_eq!(tooltip(1, 1, true), "Subagents: 1 running of 1");
        assert_eq!(tooltip(0, 10, true), "Subagents: 0 running of 10");
    }
}
