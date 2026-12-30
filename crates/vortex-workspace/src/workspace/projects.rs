//! The folders the sessions work in: choosing one, and following the one
//! the active session works in.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, PathPromptOptions, TestSupportExt, Window,
    component::{WindowExt, notification::Notification, v_flex},
};

use super::{
    Workspace,
    chats::{self, Place},
};
use crate::{
    chat_panel::ChatPanel,
    project::{Project, ProjectEvent},
    project_picker::{ProjectPicker, ProjectPickerEvent},
};

/// What Vortex was started with, until the window has what it was left with.
pub(super) struct First {
    pub(super) folder: Option<PathBuf>,
    file: Option<PathBuf>,
}

impl First {
    pub(super) fn in_folder(folder: Option<PathBuf>) -> Self {
        Self { folder, file: None }
    }
}

impl Workspace {
    /// The project the active session works in.
    pub(super) fn project<'a>(&self, cx: &'a App) -> Option<&'a Entity<Project>> {
        let panel = self.active_chat.as_ref()?;
        Some(panel.read(cx).project())
    }

    /// The project of `folder`, kept as long as the window is: its editor
    /// may hold unsaved changes.
    pub(super) fn project_at(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Project> {
        let root = vortex_sys::canonical(folder).unwrap_or_else(|_| folder.to_path_buf());
        let known = self.projects.iter().map(|(project, _)| project);
        if let Some(project) = known.into_iter().find(|p| p.read(cx).root() == root) {
            return project.clone();
        }
        crate::config::load_project(&root, cx);
        // Its settings files are watched too.
        let watch = Self::watch_config(window, cx);
        let _previous = self.config_watch.replace(watch);
        let project = cx.new(|cx| Project::new(root, window, cx));
        let data_dir = self.data_dir.clone();
        project.update(cx, |project, cx| {
            project.sessions().update(cx, |sessions, _| {
                sessions.keep_in(data_dir.as_deref());
            });
            if let Some(data) = &data_dir {
                project.keep_files_in(data, window, cx);
            }
        });
        let subscription = cx.subscribe_in(&project, window, Self::on_project);
        self.projects.push((project.clone(), subscription));
        let backends = self.backends.clone();
        project.update(cx, |project, cx| project.reload_sessions(&backends, cx));
        self.lay_out_pages(cx);
        project
    }

    fn on_project(
        &mut self,
        project: &Entity<Project>,
        event: &ProjectEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ProjectEvent::SessionsAskedAgain => {
                let backends = self.backends.clone();
                project.update(cx, |project, cx| project.reload_sessions(&backends, cx));
            }
            ProjectEvent::SessionsListed => {
                self.restore_layout(window, cx);
                self.sync_titles(project, cx);
            }
            ProjectEvent::SplitMoved(split, size) => {
                self.side_panel.splits.set(*split, *size);
                self.save_side_panel(cx);
            }
            ProjectEvent::OpenFile(path) => self.open_absolute(path.clone(), window, cx),
            ProjectEvent::AddToMessage(quote) => self.quote(quote, window, cx),
            ProjectEvent::ShowGitDiff => {
                if self.side_panel.put_away.git().1 {
                    self.toggle_diff(cx);
                }
            }
            ProjectEvent::CommitSettings => {
                self.commit_settings(vortex_settings::Scope::Project, window, cx);
            }
        }
    }

    /// The folder the side panel shows: the active session's.
    pub(crate) fn shown_folder(&self) -> Option<&Path> {
        self.shown_root.as_deref()
    }

    /// Makes `panel` the chat the user works in; the side panel shows its
    /// project.
    pub(super) fn activate(
        &mut self,
        panel: Option<Entity<ChatPanel>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_chat = panel;
        self.sync_front(cx);
        self.sync_tabs(cx);
        self.sync_title(window, cx);
        self.sync_brand(cx);
        self.sync_aside(window, cx);
        let root = self.project(cx).map(|p| p.read(cx).root().to_owned());
        if self.shown_root == root {
            return;
        }
        self.shown_root = root;
        self.load_project(window, cx);
        cx.notify();
    }

    /// Tells the tabs which chat the user is in.
    pub(super) fn sync_front(&self, cx: &mut Context<Self>) {
        for tab in &self.chats {
            let front = self.active_chat.as_ref() == Some(&tab.panel);
            tab.panel.update(cx, |panel, cx| panel.set_front(front, cx));
        }
    }

    /// Colors Vortex after the active chat's harness, and in its own
    /// neutral colors without one.
    pub(super) fn sync_brand(&self, cx: &mut Context<Self>) {
        if !crate::windows::is_front(cx) {
            return;
        }
        let brand = self
            .active_chat
            .as_ref()
            .map_or(vortex_chat::Brand::Vortex, |panel| {
                vortex_chat::Brand::of(panel.read(cx).chat().read(cx).agent_name())
            });
        crate::config::set_brand(brand, cx);
    }

    /// Starts working in `folder`: the active chat moves there when nothing
    /// was said in it, otherwise a new one opens beside it.
    pub(crate) fn open_folder(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.default_folder.as_deref() == Some(folder)
            && let Err(error) = std::fs::create_dir_all(folder)
        {
            let message = format!("Cannot make {}: {error}", folder.display());
            window.push_notification(Notification::error(message), cx);
            return;
        }
        let project = self.project_at(folder, window, cx);
        if let Err(error) = self.recent.add(project.read(cx).root()) {
            log::warn!("cannot keep the project list: {error:#}");
        }
        let active = self.active_chat.clone();
        let blank = active.filter(|panel| panel.read(cx).chat().read(cx).is_blank());
        let chat = match blank {
            Some(panel) => {
                let root = project.read(cx).root().to_owned();
                let agent = panel.read(cx).chat().read(cx).agent_name();
                let sign_in = self.next_sign_in(&root, agent, cx);
                let known = self.project_accounts.of(&root);
                panel.update(cx, |panel, cx| {
                    panel
                        .chat()
                        .update(cx, |chat, _| chat.know_project_sign_ins(known));
                    panel.move_to(project, sign_in.as_ref(), window, cx);
                });
                self.activate(Some(panel.clone()), window, cx);
                panel.read(cx).chat().clone()
            }
            None => self.add_chat(Place::Tab, &project, window, cx),
        };
        chats::focus(&chat, window, cx);
        cx.notify();
    }

    pub fn prompt_open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            if let Some(folder) = paths.into_iter().next() {
                let _ =
                    this.update_in(cx, |this, window, cx| this.open_folder(&folder, window, cx));
            }
        })
        .detach();
    }

    /// The recent folders, and the one chats without a folder work in once
    /// it exists: it is not a project the user opened, so other projects
    /// would push it out of the recent list and its conversations with it.
    pub(super) fn folders_to_pick(&self) -> Vec<PathBuf> {
        let mut folders = self.recent.folders();
        let own = self.default_folder.as_ref();
        if let Some(own) = own.filter(|own| own.is_dir() && !folders.contains(own)) {
            folders.push(own.clone());
        }
        folders
    }

    /// Leaves `folder` out of the recent ones from now on.
    pub(super) fn forget_folder(&mut self, folder: &Path) {
        if let Err(error) = self.recent.forget(folder) {
            log::warn!("cannot keep the project list: {error:#}");
        }
    }

    /// Shows the folders to work in over the active chat.
    pub(super) fn pick_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.active_chat.clone() else {
            return;
        };
        let folders = self.folders_to_pick();
        let default = self.default_folder.clone();
        panel.update(cx, |panel, cx| {
            panel.open_projects(folders, default, window, cx);
        });
    }

    /// Opens the folder named when Vortex was started, or shows the folders
    /// to choose from while no chat is open.
    pub(super) fn start_in_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = self.first.folder.take() {
            let project = self.project_at(&folder, window, cx);
            let open = self.chats_in(&project, cx);
            match open {
                Some(panel) => self.show_chat_panel(&panel, window, cx),
                None => self.open_folder(&folder, window, cx),
            }
        }
        if self.active_chat.is_none() && self.missing.is_empty() {
            self.show_start_page(window, cx);
        }
        if let Some(file) = self.first.file.take() {
            self.open_absolute(file, window, cx);
        }
    }

    pub(super) fn show_start_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folders = self.folders_to_pick();
        let default = self.default_folder.clone();
        let page =
            cx.new(|cx| ProjectPicker::new(folders, None, window, cx).offering_default(default));
        let subscription =
            cx.subscribe_in(&page, window, |this, _, event, window, cx| match event {
                ProjectPickerEvent::Pick(folder) => this.open_folder(folder, window, cx),
                ProjectPickerEvent::Browse => this.prompt_open_folder(window, cx),
                ProjectPickerEvent::Forget(folder) => this.forget_folder(folder),
                ProjectPickerEvent::Close => {}
            });
        window.focus(&page.read(cx).focus_handle(cx), cx);
        self.start_page = Some((page, subscription));
        self.sync_brand(cx);
        // With no project, only the user's own settings apply.
        self.load_project(window, cx);
        cx.notify();
    }

    /// The folders to choose from, in place of the chats while none is open.
    pub(super) fn render_start_page(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (page, _) = self.start_page.as_ref()?;
        let empty = self.active_chat.is_none() && self.missing.is_empty();
        empty.then(|| {
            v_flex()
                .id("start-page")
                .test_support()
                .size_full()
                .p_6()
                .items_center()
                .justify_center()
                .child(page.clone())
                .child(Self::render_agent_check(cx))
                .into_any_element()
        })
    }

    /// Opens `path` in the active session's editor and shows it there.
    pub(crate) fn open_absolute(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_absolute_at(path, None, window, cx);
    }

    /// Opens `file`, if any, once the window has what it was left with.
    #[must_use]
    pub fn showing_file(mut self, file: Option<PathBuf>) -> Self {
        self.first.file = file;
        self
    }

    /// Opens `path` in the editor, at `line` counted from 0.
    pub(super) fn open_absolute_at(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project(cx).cloned() else {
            // Without a session there is no editor to show it in.
            cx.open_with_system(&path);
            return;
        };
        project.update(cx, |project, cx| project.open_at(path, line, window, cx));
        self.show_page(crate::side_panel::Page::Files, window, cx);
    }

    pub(super) fn needs_project(window: &mut Window, cx: &mut Context<Self>) {
        window.push_notification(Notification::info("Open a project folder first."), cx);
    }
}
