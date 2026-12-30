//! Command handlers. Each public method backs one command in
//! `crate::commands::COMMANDS`.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, Window,
    component::{WindowExt, notification::Notification},
};

use super::Workspace;
use crate::{
    config,
    editor_pane::EditorPane,
    pickers::{self, CommandPalette, Picked, QuickOpen},
    side_panel::Page,
};

/// A file to ask for.
pub(super) struct Ask {
    pub placeholder: &'static str,
    /// What the search starts with.
    pub query: &'static str,
    /// Gets the file with its whole path.
    pub then: fn(&mut Workspace, Picked, &mut Window, &mut Context<Workspace>),
}

fn go_to(query: &'static str) -> Ask {
    Ask {
        placeholder: "Search files by name",
        query,
        then: Workspace::go_to_picked,
    }
}

impl Workspace {
    pub fn quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_file(&go_to(""), window, cx);
    }

    /// Asks for the number of the line to go to in the file shown.
    pub fn go_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_file(&go_to(":"), window, cx);
    }

    fn go_to_picked(&mut self, picked: Picked, window: &mut Window, cx: &mut Context<Self>) {
        let shown = || self.active_file(cx);
        if let Some(path) = picked.file.or_else(shown) {
            self.open_absolute_at(path, picked.line, window, cx);
        }
    }

    /// Asks for a file of the project.
    pub(super) fn pick_file(&mut self, asked: &Ask, window: &mut Window, cx: &mut Context<Self>) {
        let then = asked.then;
        let Some(project) = self.project(cx).cloned() else {
            Self::needs_project(window, cx);
            return;
        };
        project.update(cx, |project, cx| project.scan_files(window, cx));
        let view = cx.new(|cx| {
            let mut view = QuickOpen::new(&project, asked.placeholder, window, cx);
            view.ask_for(asked.query, window, cx);
            view
        });
        cx.subscribe_in(
            &view,
            window,
            move |this, _, picked: &Picked, window, cx| {
                window.close_dialog(cx);
                let root = project.read(cx).root();
                let picked = Picked {
                    file: picked.file.as_ref().map(|relative| root.join(relative)),
                    line: picked.line,
                };
                then(this, picked, window, cx);
            },
        )
        .detach();
        self.show_picker(view.clone(), window, cx);
        view.update(cx, |view, cx| view.focus(window, cx));
    }

    /// Shows `view` in place of the picker still open, if any.
    fn show_picker<V: Render>(
        &mut self,
        view: Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_picker(window, cx);
        self.picker = Some(view.downgrade().into());
        pickers::open_in_dialog(view, window, cx);
    }

    /// Does what a command stands for, with nothing over what it shows.
    pub(crate) fn command(
        &mut self,
        handler: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_picker(window, cx);
        handler(self, window, cx);
    }

    /// A picker is drawn over everything else, so what opens in its place
    /// closes it first.
    pub(super) fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.picker.take();
        if open.is_some_and(|open| open.upgrade().is_some()) {
            window.close_dialog(cx);
        }
    }

    pub fn show_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut places = self.palette_layouts();
        places.extend(self.palette_places(cx));
        let view = cx.new(|cx| CommandPalette::new(places, window, cx));
        self.show_picker(view.clone(), window, cx);
        view.update(cx, |view, cx| view.focus(window, cx));
    }

    /// The commit settings of the active chat, on `scope`'s tab.
    pub(super) fn commit_settings(
        &mut self,
        scope: vortex_settings::Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opened = match &self.active_chat {
            Some(panel) => panel.read(cx).commit_settings(scope, panel, cx),
            None => crate::commit_settings::Opened {
                scope: vortex_settings::Scope::Global,
                project: None,
                chat: None,
                own: serde_json::Value::Null,
                agents: self.backends.names(),
                models: Vec::new(),
            },
        };
        crate::commit_settings::open(opened, window, cx);
    }

    pub fn open_commit_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_settings(vortex_settings::Scope::Chat, window, cx);
    }

    pub fn open_user_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_user_file(vortex_settings::user_settings_path(), "{\n}\n", window, cx);
    }

    /// The settings file of `scope`: the user's, or the shown project's.
    pub(super) fn open_settings_file(
        &mut self,
        scope: vortex_settings::Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self
            .shown_root
            .as_deref()
            .filter(|_| scope == vortex_settings::Scope::Project)
            .map(|root| {
                let [shared, _] = vortex_settings::project_settings_paths(root);
                shared
            });
        let file = project.or_else(vortex_settings::user_settings_path);
        self.open_user_file(file, "{\n}\n", window, cx);
    }

    pub fn open_user_keybindings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_user_file(
            vortex_settings::user_keybindings_path(),
            "[\n]\n",
            window,
            cx,
        );
    }

    pub fn open_default_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = vortex_settings::DEFAULT_SETTINGS;
        self.open_virtual("Default settings", text, window, cx);
    }

    pub fn open_default_keybindings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = vortex_keymap::DEFAULT_KEYBINDINGS;
        self.open_virtual("Default keybindings", text, window, cx);
    }

    fn open_virtual(
        &mut self,
        title: &'static str,
        text: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_editor(window, cx, |pane, window, cx| {
            pane.open_virtual_json(title, text, window, cx);
        });
        self.show_page(Page::Files, window, cx);
    }

    /// Opens a user config file, creating it with `template` when missing.
    fn open_user_file(
        &mut self,
        path: Option<PathBuf>,
        template: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = path else {
            window.push_notification(Notification::error("No user config directory."), cx);
            return;
        };
        if let Err(error) = ensure_file(&path, template) {
            let message = format!("Cannot create {}: {error}", path.display());
            window.push_notification(Notification::error(message), cx);
            return;
        }
        self.open_absolute(path, window, cx);
    }

    /// Runs `command` on the active session's editor.
    pub(crate) fn with_editor(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        command: impl FnOnce(&mut EditorPane, &mut Window, &mut Context<EditorPane>),
    ) {
        if let Some(project) = self.project(cx).cloned() {
            let editor = project.read(cx).active_editor(cx);
            editor.update(cx, |pane, cx| command(pane, window, cx));
        }
    }

    /// Opens the file closed last, or without one the session closed last.
    pub fn reopen_closed_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editors = self.project(cx).map(|it| it.read(cx).editors(cx));
        let mut editors = editors.into_iter().flatten();
        let reopened =
            editors.any(|editor| editor.update(cx, |pane, cx| pane.reopen_closed(window, cx)));
        if reopened {
            self.show_page(Page::Files, window, cx);
        } else {
            self.reopen_closed_session(window, cx);
        }
    }

    /// Moves the shown file to the editor beside it, on the Files page.
    pub fn split_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx).cloned() else {
            Self::needs_project(window, cx);
            return;
        };
        if project.read(cx).active_editor(cx).read(cx).is_empty() {
            return;
        }
        self.show_page(Page::Files, window, cx);
        let files = project.read(cx).files_page().clone();
        files.update(cx, |files, cx| files.split_editor(window, cx));
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_editor(window, cx, EditorPane::save_active);
    }

    pub fn toggle_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_editor(window, cx, EditorPane::toggle_changes);
    }

    pub fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_editor(window, cx, EditorPane::close_active);
    }

    pub fn next_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_editor(window, cx, |pane, window, cx| {
            pane.activate_relative(1, window, cx);
        });
    }

    pub fn previous_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_editor(window, cx, |pane, window, cx| {
            pane.activate_relative(-1, window, cx);
        });
    }

    pub fn zoom_in(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        config::adjust_zoom(Some(1.0), cx);
    }

    pub fn zoom_out(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        config::adjust_zoom(Some(-1.0), cx);
    }

    pub fn zoom_reset(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        config::adjust_zoom(None, cx);
    }
}

fn ensure_file(path: &Path, template: &str) -> std::io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, template)
}
