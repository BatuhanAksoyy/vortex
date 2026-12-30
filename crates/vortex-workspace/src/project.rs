//! A folder sessions work in: its stored conversations, files and git
//! status. Sessions in one folder share it, so a file is open, and edited,
//! once.

mod edits;
mod finding;
mod open_files;
mod watching;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, EventEmitter, Focusable as _, Subscription, Task, Window,
    component::{WindowExt, notification::Notification},
};
use vortex_chat::Quote;
use vortex_project::ListOptions;

pub use edits::{Edits, Hand};
pub use open_files::OpenFiles;

use watching::Scan;

use crate::{
    config,
    editor_pane::{Document, EditorPane, Request, Saved},
    files_page::{FilesChanged, FilesPage},
    git_page::{GitPage, GitPageEvent},
    repo_status::{RepoStatus, StatusRead},
    search_page::SearchPage,
    session_list::{SessionList, SessionListEvent},
    side_panel::{Split, SplitMoved},
};

pub(crate) const MAX_ENTRIES: usize = 100_000;

pub enum ProjectEvent {
    /// Its conversations were listed, or could not be.
    SessionsListed,
    /// The user wants them listed again.
    SessionsAskedAgain,
    /// A file picked on the Git page, to be shown in the editor.
    OpenFile(PathBuf),
    /// The Git page asked for the commit settings.
    CommitSettings,
    /// The Git page's diff is put away and the user picked something to see.
    ShowGitDiff,
    /// Something found is to go with the message being written.
    AddToMessage(Quote),
    /// The user moved a divider inside a page.
    SplitMoved(Split, f32),
}

pub struct Project {
    root: PathBuf,
    name: String,
    sessions: Entity<SessionList>,
    repo: Entity<RepoStatus>,
    files_page: Entity<FilesPage>,
    git_page: Entity<GitPage>,
    search_page: Entity<SearchPage>,
    files: Arc<[PathBuf]>,
    /// The files and folders a message can name.
    places: Arc<[PathBuf]>,
    /// What the settings hid as the files were listed last.
    excluded: Vec<String>,
    /// Lists the files; replaced by the next scan, so a slow one cannot
    /// land after it.
    scan: Option<Task<()>>,
    keeping: Option<open_files::Keeping>,
    edits: Edits,
    watching: watching::Watching,
    _subscriptions: [Subscription; 10],
}

impl EventEmitter<ProjectEvent> for Project {}

impl Project {
    pub fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sessions = cx.new(|_| SessionList::default());
        let repo = cx.new(|_| RepoStatus::new(root.clone()));
        let editor = cx.new(|cx| EditorPane::new(root.clone(), cx));
        let aside = cx.new(|cx| EditorPane::new(root.clone(), cx));
        let panes = [editor.clone(), aside.clone()];
        let files_page = cx.new(|cx| FilesPage::new(root.clone(), panes.clone(), repo.clone(), cx));
        let git_page = cx.new(|cx| GitPage::new(repo.clone(), panes.clone(), window, cx));
        let search_page = cx.new(|cx| SearchPage::new(root.clone(), panes.clone(), window, cx));
        let subscriptions = [
            cx.subscribe(&sessions, |_, _, event, cx| match event {
                SessionListEvent::Loaded => cx.emit(ProjectEvent::SessionsListed),
                SessionListEvent::AskedAgain => cx.emit(ProjectEvent::SessionsAskedAgain),
            }),
            follow_saves(&editor, window, cx),
            follow_saves(&aside, window, cx),
            // Read together: what a file is compared with may have changed.
            cx.subscribe_in(&repo, window, |this, _, _: &StatusRead, window, cx| {
                this.follow_renames(cx);
                for editor in this.editors(cx) {
                    editor.update(cx, |editor, cx| editor.refresh(window, cx));
                }
            }),
            cx.subscribe_in(
                &files_page,
                window,
                |this, _, _: &FilesChanged, window, cx| {
                    this.refresh(window, cx);
                },
            ),
            follow_splits(&files_page, cx),
            follow_splits(&search_page, cx),
            follow_splits(&git_page, cx),
            cx.subscribe(&search_page, |_, _, quote: &Quote, cx| {
                cx.emit(ProjectEvent::AddToMessage(quote.clone()));
            }),
            cx.subscribe(&git_page, |_, _, event, cx| match event {
                GitPageEvent::OpenFile(path) => cx.emit(ProjectEvent::OpenFile(path.clone())),
                GitPageEvent::CommitSettings => cx.emit(ProjectEvent::CommitSettings),
                GitPageEvent::ShowDiff => cx.emit(ProjectEvent::ShowGitDiff),
            }),
        ];
        // A worktree Vortex made is named by the time it was made at.
        let main = vortex_git::main_checkout_of(&root);
        Self {
            name: folder_name(main.as_deref().unwrap_or(&root)),
            root,
            sessions,
            repo,
            files_page,
            git_page,
            search_page,
            files: Arc::from([]),
            places: Arc::from([]),
            excluded: Vec::new(),
            scan: None,
            keeping: None,
            edits: Edits::default(),
            watching: watching::Watching::default(),
            _subscriptions: subscriptions,
        }
    }

    fn on_saved(&mut self, saved: &Saved, window: &mut Window, cx: &mut Context<Self>) {
        self.edits.add(saved.path.clone(), Hand::User);
        self.repo.update(cx, RepoStatus::refresh);
        if saved.anew {
            self.scan_files(window, cx);
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What it is called: its folder, or for a worktree of Vortex's the
    /// folder of the checkout it was made from.
    pub fn name(&self) -> String {
        self.name.clone()
    }

    /// What git says is changed in the project, read again as files change.
    pub fn repo(&self) -> &Entity<RepoStatus> {
        &self.repo
    }

    pub fn sessions(&self) -> &Entity<SessionList> {
        &self.sessions
    }

    /// The editor pane the editor's commands go to: the one last clicked.
    pub fn active_editor(&self, cx: &gpui_kit::App) -> Entity<EditorPane> {
        self.files_page.read(cx).active_editor(cx).clone()
    }

    /// Both editor panes of the Files page.
    pub fn editors(&self, cx: &gpui_kit::App) -> [Entity<EditorPane>; 2] {
        self.files_page.read(cx).editors()
    }

    /// The files edited and not saved.
    pub fn unsaved(&self, cx: &gpui_kit::App) -> Vec<Entity<Document>> {
        let editors = self.editors(cx).into_iter();
        editors
            .flat_map(|editor| editor.read(cx).unsaved(cx))
            .collect()
    }

    pub fn save_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for document in self.unsaved(cx) {
            let save = document.update(cx, |document, cx| document.save(window, cx));
            save.detach();
        }
    }

    /// `path` below the folder as it was opened: git names files by the
    /// repository's real path.
    fn shown(&self, path: PathBuf) -> PathBuf {
        let Ok(real) = vortex_sys::canonical(&self.root) else {
            return path;
        };
        match path.strip_prefix(real) {
            Ok(relative) => self.root.join(relative),
            Err(_) => path,
        }
    }

    /// Follows the files git says were renamed, so that what is typed next
    /// goes to where they are now.
    fn follow_renames(&self, cx: &mut Context<Self>) {
        let Some(status) = self.repo.read(cx).status() else {
            return;
        };
        let renamed: Vec<_> = status
            .changes
            .iter()
            .filter_map(|change| {
                let from = status.root.join(change.original.as_ref()?);
                Some((from, status.root.join(&change.path)))
            })
            .filter(|(from, to)| !from.exists() && to.exists())
            .collect();
        for (from, to) in renamed {
            let (from, to) = (self.shown(from), self.shown(to));
            self.files_page
                .update(cx, |page, cx| page.renamed_file(&from, &to, cx));
        }
    }

    pub fn files_page(&self) -> &Entity<FilesPage> {
        &self.files_page
    }

    pub fn git_page(&self) -> &Entity<GitPage> {
        &self.git_page
    }

    pub fn search_page(&self) -> &Entity<SearchPage> {
        &self.search_page
    }

    pub fn files(&self) -> Arc<[PathBuf]> {
        self.files.clone()
    }

    /// Lists the conversations every harness stored for the folder, as one
    /// list.
    pub fn reload_sessions(&self, backends: &vortex_chat::Backends, cx: &mut Context<Self>) {
        let listing = crate::session_list::merged(backends, &self.root);
        self.sessions
            .update(cx, |sessions, cx| sessions.reload(listing, cx));
    }

    /// Reads the files and git status again: agents and other programs
    /// change both behind Vortex's back.
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.repo.update(cx, RepoStatus::refresh);
        self.scan_files(window, cx);
    }

    pub fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for editor in self.editors(cx) {
            editor.update(cx, |pane, cx| pane.apply_settings(window, cx));
        }
        if self.excluded != config::settings(cx).files.exclude {
            self.scan_files(window, cx);
        }
    }

    pub fn scan_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root.clone();
        self.excluded
            .clone_from(&config::settings(cx).files.exclude);
        let options = ListOptions {
            exclude: self.excluded.clone(),
            limit: MAX_ENTRIES,
        };
        let scan = cx.background_spawn(async move {
            anyhow::ensure!(root.is_dir(), "the folder is gone");
            vortex_project::list_files(&root, &options).map(|list| Scan::of(&root, &list))
        });
        self.scan = Some(cx.spawn_in(window, async move |this, cx| {
            let result = scan.await;
            let _ = this.update_in(cx, |this, window, cx| this.apply_scan(result, window, cx));
        }));
    }

    fn apply_scan(
        &mut self,
        result: anyhow::Result<Scan>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(Scan {
                files,
                places,
                tree,
                folders,
                truncated,
            }) => {
                self.places = places;
                self.listed(folders);
                let first = self.files.is_empty();
                self.files = files.clone();
                self.search_page.update(cx, |page, _| page.set_files(files));
                self.files_page.update(cx, |page, cx| {
                    page.set_gone(false, cx);
                    page.set_files(tree, cx);
                });
                cx.notify();
                if truncated && first {
                    let message = format!("Showing the first {MAX_ENTRIES} entries.");
                    window.push_notification(Notification::info(message), cx);
                }
            }
            // Listed again as files change, so it is said where they were
            // rather than in a notice each time.
            Err(_) if !self.root.is_dir() => {
                self.files_page
                    .update(cx, |page, cx| page.set_gone(true, cx));
            }
            Err(error) => {
                let message = format!("Cannot list project files: {error:#}");
                window.push_notification(Notification::error(message), cx);
            }
        }
    }

    /// Opens `path` in the editor and selects it in the tree.
    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_at(path, None, window, cx);
    }

    /// Opens `path` as [`open`](Self::open) does, at `line` counted from 0.
    pub fn open_at(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_as(Request::at(path, line), window, cx);
    }

    /// Opens what `request` asks for, below the folder as it was opened.
    pub fn open_as(&mut self, mut request: Request, window: &mut Window, cx: &mut Context<Self>) {
        request.path = self.shown(request.path);
        self.files_page.update(cx, |files, cx| {
            if let Ok(relative) = request.path.strip_prefix(&self.root) {
                files.reveal(relative, cx);
            }
            files.open_in_editor(request, window, cx);
        });
    }

    /// Whether the user's keys go to one of the pages.
    pub fn has_keyboard(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        let editors = self.editors(cx);
        let mut editors = editors.iter().map(|editor| editor.focus_handle(cx));
        editors.any(|focus| focus.contains_focused(window, cx))
            || self
                .search_page
                .focus_handle(cx)
                .contains_focused(window, cx)
            || self.git_page.read(cx).has_keyboard(window, cx)
    }
}

fn follow_saves(
    editor: &Entity<EditorPane>,
    window: &mut Window,
    cx: &mut Context<Project>,
) -> Subscription {
    cx.subscribe_in(editor, window, |this, _, saved, window, cx| {
        this.on_saved(saved, window, cx);
    })
}

fn follow_splits<P: EventEmitter<SplitMoved>>(
    page: &Entity<P>,
    cx: &mut Context<Project>,
) -> Subscription {
    cx.subscribe(page, |_, _, moved: &SplitMoved, cx| {
        cx.emit(ProjectEvent::SplitMoved(moved.0, moved.1));
    })
}

pub fn folder_name(root: &Path) -> String {
    let name = root.file_name().unwrap_or(root.as_os_str());
    name.to_string_lossy().into_owned()
}
