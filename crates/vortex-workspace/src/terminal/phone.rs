//! The agent's terminals as a paired phone shows them. The user's own are
//! left out: nothing says that what they typed there is for a phone.

use gpui_kit::{App, Context};
use vortex_remote::{EntryStatus, TerminalRow};

use super::{TerminalPanel, TerminalTabs};

/// The lines a phone reads of each.
const LINES: usize = 200;

impl TerminalTabs {
    fn agents<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = &'a TerminalPanel> {
        let panels = self.tabs().iter().map(|panel| panel.read(cx));
        panels.filter(|panel| panel.opener().is_some())
    }

    /// How many the agent opened, and how many of them run something.
    pub fn agent_count(&self, cx: &App) -> (usize, usize) {
        let busy = self.agents(cx).filter(|panel| panel.is_busy()).count();
        (self.agents(cx).count(), busy)
    }

    pub fn phone_rows(&self, cx: &App) -> Vec<TerminalRow> {
        self.agents(cx).map(TerminalPanel::phone_row).collect()
    }

    /// Interrupts what runs in the agent's terminal `number`.
    pub fn stop_from_phone(&self, number: u32, cx: &mut Context<Self>) -> Result<(), String> {
        let gone = || "That terminal is closed.".to_owned();
        let panel = self.numbered(number, cx).ok_or_else(gone)?;
        let panel = panel.read(cx);
        if panel.opener().is_none() {
            return Err(gone());
        }
        panel.send(None, &["ctrl+c".to_owned()])
    }
}

impl TerminalPanel {
    fn phone_row(&self) -> TerminalRow {
        let status = match self.work.code() {
            Some(0) => Some(EntryStatus::Ok),
            Some(_) => Some(EntryStatus::Error),
            None => self.is_busy().then_some(EntryStatus::Pending),
        };
        let says = self.work.said().unwrap_or_else(|| {
            let says = if self.is_busy() { "running" } else { "idle" };
            says.to_owned()
        });
        TerminalRow {
            number: self.number(),
            name: self.label().to_string(),
            status,
            says,
            lines: self
                .shell()
                .map_or_else(|why| why, |shell| shell.text(LINES)),
        }
    }
}
