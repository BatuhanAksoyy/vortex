//! What the window is called: the session worked in, how it stands and its
//! project, after how many sessions wait for the user, so windows of one
//! project are told apart where the system lists them.

use gpui_kit::{App, Context, Window};

use super::Workspace;
use crate::chat_panel::Mark;

#[derive(Default)]
pub(super) struct Title {
    shown: String,
    waiting: usize,
}

impl Workspace {
    /// Follows the active session to its project.
    pub(super) fn load_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_title(window, cx);
        self.reload_config(window, cx);
        let watch = Self::watch_config(window, cx);
        let _previous = self.config_watch.replace(watch);
        if let Some(project) = self.project(cx).cloned() {
            // Also while the panel is closed: going to a file needs them.
            project.update(cx, |project, cx| project.scan_files(window, cx));
        }
        self.refresh_project(window, cx);
    }

    /// How many sessions wait for the user.
    pub(super) fn waiting_sessions(&self, cx: &App) -> usize {
        let panels = self.chats.iter().map(|tab| tab.panel.read(cx));
        panels.filter(|panel| panel.is_waiting(cx)).count()
    }

    /// Names the window anew when what its name tells changed.
    pub(super) fn sync_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = self.waiting_sessions(cx);
        if self.title.waiting != waiting {
            self.title.waiting = waiting;
            // The title bar tells it too.
            cx.notify();
        }
        let title = self.window_title(waiting, cx);
        if self.title.shown != title {
            window.set_window_title(&title);
            self.title.shown = title;
        }
    }

    /// The window's name for a menu that offers it.
    pub(crate) fn name(&self, cx: &App) -> String {
        let Some(panel) = &self.active_chat else {
            return "An empty window".to_owned();
        };
        let panel = panel.read(cx);
        let session = crate::chat_panel::tab_title(panel.chat().read(cx).title());
        format!("{} · {session}", panel.project().read(cx).name())
    }

    fn window_title(&self, waiting: usize, cx: &App) -> String {
        let Some(panel) = &self.active_chat else {
            return "Vortex".to_owned();
        };
        let panel = panel.read(cx);
        let session = panel.chat().read(cx).title().map(str::to_owned);
        let state = match panel.mark_shown(cx) {
            Some(Mark::Waiting) => Some("Waiting for you".to_owned()),
            Some(Mark::Working) => Some("Working".to_owned()),
            Some(Mark::Finished) | None => None,
        };
        let parts = [session, state, Some(panel.project().read(cx).name())];
        let named = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let count = match waiting {
            0 => String::new(),
            count => format!("({count}) "),
        };
        format!("{count}{named} — Vortex")
    }
}
