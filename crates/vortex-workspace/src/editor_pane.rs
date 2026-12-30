//! The editor's tabs, each an open file.

mod auto_save;
mod changes;
mod closing;
mod comparing;
mod disk;
mod document;
mod kept_tabs;
mod line_keys;
mod minimap;
mod moving;
mod opening;
mod options;
mod picture;
mod preview;
mod reading;
mod replacing;
mod room;
mod saving;
mod status;
mod strip;
mod tab_menu;
mod tab_names;
mod tabbing;
mod text_menu;
mod two_files;
mod unshown;

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, TestSupportExt, Window,
    component::{ActiveTheme, v_flex},
    div,
};

use crate::tab_strip::TabStrip;

pub use document::Document;
pub use kept_tabs::{KeptTabs, open_kept};
pub use opening::{Request, Spot};
pub use room::readable_width;

/// A file was written.
#[derive(Clone)]
pub struct Saved {
    pub path: PathBuf,
    /// It was not there before.
    pub anew: bool,
}

/// The file is gone and the user wants its tab closed.
pub struct AskClose;

/// A link in a rendered Markdown file led to this local file.
pub struct OpenLink {
    pub path: PathBuf,
    /// From 0.
    pub line: Option<u32>,
    /// The heading to show, as links name it.
    pub heading: Option<String>,
}

/// Whether the file shown gets the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyboard {
    Taken,
    LeftWhereItIs,
}

impl Keyboard {
    /// A file shown by one click of a list leaves the list its keys.
    pub fn after_clicks(count: usize) -> Self {
        if count > 1 {
            Self::Taken
        } else {
            Self::LeftWhereItIs
        }
    }
}

impl EventEmitter<Saved> for EditorPane {}

struct EditorTab {
    id: u64,
    document: Entity<Document>,
    _subscriptions: [Subscription; 4],
}

pub struct EditorPane {
    /// The project's folder, which copied relative paths start from.
    root: PathBuf,
    tabs: Vec<EditorTab>,
    active: Option<usize>,
    next_id: u64,
    /// The file whose tab was right-clicked, until its menu is built.
    menu_for: Option<Entity<Document>>,
    strip: TabStrip,
    focus_handle: FocusHandle,
    tabbing: tabbing::Tabbing,
    /// The files closed here, the latest last, each where its cursor was.
    closed: Vec<(PathBuf, Spot)>,
}

impl EditorPane {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            root,
            tabs: Vec::new(),
            active: None,
            next_id: 0,
            menu_for: None,
            strip: TabStrip::default(),
            focus_handle: cx.focus_handle(),
            tabbing: tabbing::Tabbing::follow(cx),
            closed: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn active_path<'a>(&self, cx: &'a gpui_kit::App) -> Option<&'a Path> {
        self.active_document()?.read(cx).path()
    }

    fn active_document(&self) -> Option<&Entity<Document>> {
        Some(&self.tabs.get(self.active?)?.document)
    }

    /// The files edited and not saved.
    pub fn unsaved(&self, cx: &gpui_kit::App) -> Vec<Entity<Document>> {
        let documents = self.documents();
        let unsaved = documents.filter(|document| document.read(cx).is_dirty());
        unsaved.cloned().collect()
    }

    fn documents(&self) -> impl Iterator<Item = &Entity<Document>> {
        self.tabs.iter().map(|tab| &tab.document)
    }

    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.show_tab(ix, Keyboard::Taken, window, cx);
    }

    /// Ignores a stale index: a tab's close button also clicks the tab bar,
    /// which then reports the tab it just removed.
    fn show_tab(
        &mut self,
        ix: usize,
        keyboard: Keyboard,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(ix) else {
            return;
        };
        if keyboard == Keyboard::Taken {
            tab.document
                .update(cx, |document, cx| document.focus(window, cx));
        }
        self.active = Some(ix);
        self.strip.reveal(ix);
        cx.notify();
    }

    pub fn activate_relative(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(active), Ok(len)) = (self.active, isize::try_from(self.tabs.len())) else {
            return;
        };
        let Ok(active) = isize::try_from(active) else {
            return;
        };
        if let Ok(next) = usize::try_from((active + step).rem_euclid(len)) {
            self.activate(next, window, cx);
        }
    }

    pub fn save_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(document) = self.active_document() {
            let save = document.update(cx, |document, cx| document.save(window, cx));
            save.detach();
        }
    }

    pub fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.switch_view(Document::toggle_preview, window, cx);
    }

    pub fn toggle_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.switch_view(Document::toggle_changes, window, cx);
    }

    fn switch_view(
        &self,
        switch: fn(&mut Document, &mut Context<Document>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(document) = self.active_document() {
            document.update(cx, |document, cx| {
                switch(document, cx);
                document.focus(window, cx);
            });
        }
    }

    /// Reads the open files again, as they may have changed on disk.
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for document in self.documents() {
            document.update(cx, |document, cx| document.refresh(window, cx));
        }
    }

    /// The files that are open.
    pub fn open_paths(&self, cx: &gpui_kit::App) -> Vec<PathBuf> {
        let paths = self.documents().map(|document| document.read(cx).path());
        paths.flatten().map(Path::to_owned).collect()
    }

    /// Follows the files in `from` to `to`, which it was renamed to.
    pub fn renamed(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        for document in self.documents() {
            let path = document.read(cx).path();
            if let Some(path) = path.and_then(|path| renamed_path(path, from, to)) {
                document.update(cx, |document, cx| document.moved_to(path, cx));
            }
        }
    }

    /// Closes the files in `path`, which was deleted, but those with unsaved
    /// changes.
    pub fn deleted(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let gone: Vec<Entity<Document>> = self
            .documents()
            .filter(|document| {
                let document = document.read(cx);
                let inside = document.path().is_some_and(|open| open.starts_with(path));
                inside && !document.is_dirty()
            })
            .cloned()
            .collect();
        for document in gone {
            self.remove(&document, window, cx);
        }
    }

    pub fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for document in self.documents() {
            document.update(cx, |document, cx| document.apply_settings(window, cx));
        }
    }
}

/// Where `path` is after `from`, it or a folder above it, became `to`.
fn renamed_path(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let inside = path.strip_prefix(from).ok()?;
    // Joining nothing would end the path with a slash.
    if inside.as_os_str().is_empty() {
        return Some(to.to_path_buf());
    }
    Some(to.join(inside))
}

impl Focusable for EditorPane {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for EditorPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = self.render_tab_hint(window, cx);
        let body = match self.active_document() {
            Some(document) => document.clone().into_any_element(),
            None => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child("Open a file from the tree or press Ctrl+P")
                .into_any_element(),
        };
        v_flex()
            .id("editor-pane")
            .test_support()
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(cx.theme().background)
            .when(!self.tabs.is_empty(), |this| {
                this.child(self.render_strip(cx))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .children(hint),
            )
    }
}
