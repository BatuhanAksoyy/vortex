//! Reloading the configuration when its files change.

use futures::StreamExt as _;
use gpui_kit::{
    BackgroundExecutor, Context, Task, Window, component::WindowExt,
    component::notification::Notification,
};

use super::{CONFIG_DEBOUNCE, Workspace};
use crate::config;

impl Workspace {
    /// Reloads configuration whenever a settings or keybindings file changes.
    pub(super) fn watch_config(window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let (sender, mut receiver) = futures::channel::mpsc::unbounded::<()>();
        let files = config::watched_files(cx);
        let watcher = vortex_settings::FileWatcher::new(&files, move || {
            let _ = sender.unbounded_send(());
        });
        let watcher = match watcher {
            Ok(watcher) => watcher,
            Err(error) => {
                let message = format!("Settings will not reload automatically: {error:#}");
                window.push_notification(Notification::warning(message), cx);
                return Task::ready(());
            }
        };
        cx.spawn_in(window, async move |this, cx| {
            let _watcher = watcher;
            while next_change(&mut receiver, cx.background_executor()).await
                && this.update_in(cx, Self::reload_config).is_ok()
            {}
        })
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
