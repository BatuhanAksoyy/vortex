//! What a window keeps of itself for the next start: its place on screen,
//! and, once the user closes it, nothing.

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Window};

use super::Workspace;
use crate::{
    kept_windows::{KeptWindows, Place},
    saved_layout::LayoutFile,
    windows,
};

pub(super) struct Kept {
    windows: KeptWindows,
    layouts: LayoutFile,
    key: String,
    side_panel: PathBuf,
}

impl Workspace {
    /// Opens again at the next start: keeps the chats as [`keeping_layouts_in`]
    /// does, under `key`, and where the window is.
    ///
    /// [`keeping_layouts_in`]: Workspace::keeping_layouts_in
    #[must_use]
    pub(crate) fn keeping_window(
        mut self,
        layouts: &Path,
        key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        self = self.keeping_layouts_under(layouts.to_path_buf(), &key);
        let side_panel = self.keep_own_side_panel(layouts, &key);
        let kept = Kept {
            windows: KeptWindows::beside(layouts),
            layouts: LayoutFile::new(layouts.to_path_buf()).for_window(&key),
            key,
            side_panel,
        };
        kept.keep_place(window, cx);
        self.kept = Some(kept);
        cx.observe_window_bounds(window, |this, window, cx| {
            if let Some(kept) = &this.kept {
                kept.keep_place(window, cx);
            }
        })
        .detach();
        cx.on_release(|this, cx| {
            // Closed by the user, with others left open: it stays closed.
            // Quitting, or closing the last one, keeps it for the next start.
            if windows::closed_by_the_user(cx)
                && let Some(kept) = this.kept.take()
            {
                kept.forget();
            }
        })
        .detach();
        self
    }

    /// Each further window keeps the side panel its own way, starting from
    /// the first one's.
    fn keep_own_side_panel(&mut self, layouts: &Path, key: &str) -> PathBuf {
        let shared = layouts.with_file_name("side-panel.json");
        if key == crate::kept_windows::FIRST {
            return shared;
        }
        let own = layouts.with_file_name(format!("side-panel-{key}.json"));
        let kept = if own.exists() { &own } else { &shared };
        self.side_panel = crate::side_panel::SidePanel::load(kept);
        self.side_panel_file = Some(own.clone());
        own
    }
}

impl Kept {
    fn keep_place(&self, window: &Window, cx: &gpui_kit::App) {
        if let Err(error) = self.windows.keep(&self.key, Place::of(window, cx)) {
            log::warn!("cannot keep where the window is: {error:#}");
        }
    }

    fn forget(self) {
        let forgotten = self
            .windows
            .forget(&self.key)
            .and_then(|()| self.layouts.save(None));
        if let Err(error) = forgotten {
            log::warn!("cannot forget a closed window: {error:#}");
        }
        if self.key != crate::kept_windows::FIRST {
            // Absent when the window never changed it.
            let _ = std::fs::remove_file(&self.side_panel);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, rc::Rc};

    use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext, WindowOptions};
    use vortex_accounts::Accounts;

    use super::*;

    fn open(cx: &mut TestAppContext, data: &Path, key: &str) -> AnyWindowHandle {
        let accounts = Accounts::load(data.to_owned()).unwrap();
        let (layouts, key) = (data.join("layouts.json"), key.to_owned());
        let backend = vortex_agent_claude::ClaudeBackend::new(PathBuf::from("/no/claude"));
        let build = move |window: &mut Window, cx: &mut gpui_kit::App| {
            let accounts = cx.new(|_| accounts);
            cx.new(|cx| {
                let workspace = Workspace::new(None, Rc::new(backend), accounts, window, cx);
                workspace.keeping_window(&layouts, key, window, cx)
            })
        };
        let (window, _) = cx
            .update(|cx| gpui_kit::open_window(WindowOptions::default(), cx, build))
            .unwrap();
        cx.run_until_parked();
        window
    }

    fn close(cx: &mut TestAppContext, window: AnyWindowHandle) {
        cx.update_window(window, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }

    fn keys(data: &Path) -> Vec<String> {
        let kept = KeptWindows::beside(&data.join("layouts.json"));
        kept.load().into_keys().collect()
    }

    #[gpui_kit::test]
    fn a_window_closed_among_others_stays_closed_and_the_last_one_is_kept(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::init);
        let dir = tempfile::tempdir().unwrap();
        let first = open(cx, dir.path(), "window");
        let second = open(cx, dir.path(), "window-2");
        assert_eq!(keys(dir.path()), ["window", "window-2"]);
        close(cx, second);
        assert_eq!(keys(dir.path()), ["window"]);
        close(cx, first);
        assert_eq!(keys(dir.path()), ["window"], "opened again next time");
    }
}
