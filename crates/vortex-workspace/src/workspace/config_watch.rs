//! Reloading the configuration when its files change.

use futures::StreamExt as _;
use gpui_kit::{
    BackgroundExecutor, Context, Task, Window, component::WindowExt,
    component::notification::Notification,
};

use super::{CONFIG_DEBOUNCE, Workspace};
use crate::{chat_panel::ChatPanel, config, remote};

impl Workspace {
    /// Reloads configuration whenever a settings or keybindings file changes.
    pub(super) fn watch_config(window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let (sender, mut receiver) = futures::channel::mpsc::unbounded::<()>();
        let files = config::watched_files(cx);
        let watch = move || {
            let sender = sender.clone();
            vortex_settings::FileWatcher::new(&files, move || {
                let _ = sender.unbounded_send(());
            })
        };
        let mut watcher = match watch() {
            Ok(watcher) => watcher,
            Err(error) => {
                let message = format!("Settings will not reload automatically: {error:#}");
                window.push_notification(Notification::warning(message), cx);
                return Task::ready(());
            }
        };
        cx.spawn_in(window, async move |this, cx| {
            let mut alive = true;
            while alive && next_change(&mut receiver, cx.background_executor()).await {
                // Before reading, so what is written meanwhile is not missed.
                watcher = match watcher.waits_for_folder().then(&watch) {
                    Some(Ok(within)) => within,
                    _ => watcher,
                };
                alive = this.update_in(cx, Self::reload_config).is_ok();
            }
        })
    }

    pub(super) fn reload_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A window behind reloads for the front one's project, so that two
        // windows do not take turns setting the app's look.
        let root = if crate::windows::is_front(cx) {
            self.shown_root.clone()
        } else {
            config::applied_root(cx)
        };
        let problems = config::reload(root.as_deref(), cx);
        self.tell_problems(problems, window, cx);
        self.apply_settings(window, cx);
        self.recheck_clis(cx);
    }

    /// Shows what is wrong with the settings, once and until it is put
    /// right or the user closes it: every reload finds the same again.
    fn tell_problems(
        &mut self,
        problems: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        struct SettingsProblems;
        if self.settings_problems == problems {
            return;
        }
        window.remove_notification::<SettingsProblems>(cx);
        if !problems.is_empty() {
            let note = Notification::warning(problems.join("\n"))
                .id::<SettingsProblems>()
                .autohide(false);
            window.push_notification(note, cx);
        }
        self.settings_problems = problems;
    }

    /// Takes the app's settings back for this window's project, after a
    /// window of another project had them. Its problems were told when the
    /// project loaded.
    pub(super) fn follow_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if config::applied_root(cx) == self.shown_root {
            return;
        }
        config::reload(self.shown_root.as_deref(), cx);
        self.apply_settings(window, cx);
        self.recheck_clis(cx);
    }

    /// Passes the app's settings on to this window's editors and chats.
    fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (project, _) in &self.projects {
            for editor in project.read(cx).editors(cx) {
                editor.update(cx, |pane, cx| pane.apply_settings(window, cx));
            }
        }
        for tab in &self.chats {
            tab.panel.update(cx, ChatPanel::settings_changed);
        }
        remote::hub(cx).read(cx).theme_changed(cx);
        // The terminal may have moved to or from under the chats.
        self.sync_terminal(window, cx);
        self.reread_settings_page(cx);
        self.reread_shortcuts_page(cx);
        cx.notify();
    }
}

/// Waits for a file change, then for the burst of follow-up events an editor
/// save produces to settle. Returns `false` once the watcher is gone.
async fn next_change(
    receiver: &mut futures::channel::mpsc::UnboundedReceiver<()>,
    executor: &BackgroundExecutor,
) -> bool {
    if receiver.next().await.is_none() {
        return false;
    }
    executor.timer(CONFIG_DEBOUNCE).await;
    while receiver.try_recv().is_ok() {}
    true
}
