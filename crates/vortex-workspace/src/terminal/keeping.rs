//! What of a session's terminals is there again at the next start: their
//! tabs and names, what each showed last, and which ran something. Shells
//! and commands start only when the user has them do so.

use std::path::PathBuf;

use gpui_kit::{Context, Window};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use vortex_terminal::Terminal;

use super::{Before, State, TerminalPanel, TerminalTabs};

/// The lines of each kept; more is history nobody goes back to.
const LINES: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptTerminal {
    pub number: u32,
    /// The one the user gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether the chat's agent opened it.
    #[serde(default)]
    pub of_agent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Before>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptTerminals {
    pub tabs: Vec<KeptTerminal>,
    /// The places among the tabs of those shown side by side.
    pub shown: Vec<usize>,
    pub active: usize,
}

impl TerminalPanel {
    fn to_keep(&self) -> KeptTerminal {
        let before = match &self.state {
            State::Asleep(before) => before.clone(),
            State::Running(terminal) => Some(self.showing(terminal)),
            State::Failed(_) | State::Exited => None,
        };
        KeptTerminal {
            number: self.number,
            name: self.work.name.clone(),
            of_agent: self.opener.is_some(),
            folder: self.home.folder.clone(),
            before,
        }
    }

    fn showing(&self, terminal: &Terminal) -> Before {
        // A full-screen program's is no output to go back to.
        let text = if terminal.is_full_screen() {
            String::new()
        } else {
            terminal.text(LINES)
        };
        Before {
            text,
            at: Timestamp::now().as_second(),
            command: self.work.running().map(str::to_owned),
        }
    }
}

impl TerminalTabs {
    /// `None` when there is nothing to come back to.
    pub fn to_keep(&self, cx: &gpui_kit::App) -> Option<KeptTerminals> {
        let tabs: Vec<KeptTerminal> = self.tabs.iter().map(|it| it.read(cx).to_keep()).collect();
        let shown = self.shown.iter();
        let shown = shown.filter_map(|shown| self.tabs.iter().position(|tab| tab == shown));
        let used = |tab: &KeptTerminal| tab.before.is_some() || tab.name.is_some();
        tabs.iter().any(used).then(|| KeptTerminals {
            shown: shown.collect(),
            active: self.active,
            tabs,
        })
    }

    /// Has the tabs of `kept`, each waiting for a key to start its shell.
    pub fn restore(&mut self, kept: KeptTerminals, window: &mut Window, cx: &mut Context<Self>) {
        let KeptTerminals {
            tabs,
            shown,
            active,
        } = kept;
        for tab in tabs {
            let opener = tab.of_agent.then_some(self.agent);
            let folder = tab.folder.filter(|folder| folder.is_dir());
            let home = self.home.at(folder.as_deref());
            self.next = tab.number;
            let panel = self.add(home, opener, window, cx);
            panel.update(cx, |panel, _| {
                panel.work.name = tab.name;
                panel.sleep_after(tab.before);
            });
        }
        let highest = self.tabs.iter().map(|tab| tab.read(cx).number()).max();
        self.next = highest.unwrap_or_default() + 1;
        self.active = active.min(self.tabs.len().saturating_sub(1));
        let shown = shown
            .into_iter()
            .filter_map(|at| self.tabs.get(at).cloned());
        self.shown = shown.collect();
        self.show_active(None);
    }
}
