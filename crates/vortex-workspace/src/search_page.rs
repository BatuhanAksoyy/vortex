//! The Search page, which the side panel shows beside the chats: text found
//! in the project's files beside the editor, which opens a hit at its line.

mod results;

use std::{
    ops::Range,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollStrategy, Subscription, Task,
    TestSupportExt, UniformListScrollHandle, Window,
    component::{
        input::{InputEvent, InputState},
        resizable::{ResizableState, h_resizable, resizable_panel},
        v_flex,
    },
    px,
};
use vortex_project::Found;

use crate::{
    editor_pane::{EditorPane, Spot},
    side_panel::{SidePanel, Split, SplitMoved, Splits},
};

const LIST_WIDTH_REMS: f32 = 20.0;
/// Typing faster than this searches once, at the end.
const TYPING: Duration = Duration::from_millis(250);

/// A row of the results: a file, then its hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    File { first: usize, count: usize },
    Hit(usize),
}

pub struct SearchPage {
    root: PathBuf,
    editor: Entity<EditorPane>,
    files: Arc<[PathBuf]>,
    query: Entity<InputState>,
    match_case: bool,
    found: Found,
    rows: Vec<Row>,
    /// The hit last opened or gone to with the arrows, which Enter opens.
    picked: Option<usize>,
    /// The search running, and how to stop it.
    running: Option<(Task<()>, Arc<AtomicBool>)>,
    typing: Task<()>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    /// Held here, not by the window, so the split the user sized outlives
    /// the panel being closed.
    split: Entity<ResizableState>,
    /// The dividers as the last start left them.
    kept_splits: Splits,
    _query: Subscription,
}

impl SearchPage {
    pub fn new(
        root: PathBuf,
        editor: Entity<EditorPane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search in files"));
        let typed = cx.subscribe_in(&query, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => match this.picked {
                Some(hit) => this.open(hit, window, cx),
                None => this.search(cx),
            },
            InputEvent::Change => this.search_soon(cx),
            InputEvent::Blur | InputEvent::Focus => {}
        });
        Self {
            root,
            editor,
            files: Arc::from([]),
            query,
            match_case: false,
            found: Found::default(),
            rows: Vec::new(),
            picked: None,
            running: None,
            typing: Task::ready(()),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            split: cx.new(|_| ResizableState::default()),
            kept_splits: Splits::default(),
            _query: typed,
        }
    }

    /// The files to look through, as the project lists them.
    pub fn set_files(&mut self, files: Arc<[PathBuf]>) {
        self.files = files;
    }

    /// Puts the keyboard in the search box, with its text selected.
    pub fn focus_query(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |query, cx| {
            query.focus(window, cx);
            query.select_all(window, cx);
        });
    }

    fn search_soon(&mut self, cx: &mut Context<Self>) {
        // What is listed is no longer what is asked for.
        self.picked = None;
        self.typing = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING).await;
            let _ = this.update(cx, Self::search);
        });
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        if let Some((_, stop)) = self.running.take() {
            stop.store(true, Ordering::Relaxed);
        }
        let query = self.query.read(cx).value().to_string();
        let (root, files, match_case) = (self.root.clone(), self.files.clone(), self.match_case);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let found = cx.background_spawn(async move {
            vortex_project::search(&root, &files, &query, match_case, &stopped)
        });
        let task = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| this.show(found, cx));
        });
        self.running = Some((task, stop));
        cx.notify();
    }

    fn show(&mut self, found: Found, cx: &mut Context<Self>) {
        self.running = None;
        self.rows = rows(&found);
        self.found = found;
        self.picked = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn toggle_case(&mut self, cx: &mut Context<Self>) {
        self.match_case = !self.match_case;
        self.search(cx);
    }

    fn open(&mut self, hit: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = self.found.hits.get(hit) else {
            return;
        };
        let path = self.root.join(&found.path);
        let length = found.matches.first().map_or(0, Range::len);
        let spot = Spot {
            line: found.line,
            columns: found.column..found.column + length,
        };
        self.picked = Some(hit);
        self.editor.update(cx, |editor, cx| {
            editor.open_at(path, Some(spot), window, cx);
        });
        cx.notify();
    }

    /// Goes to the hit after the picked one, or before it. The keyboard
    /// stays in the box, so typing goes on with the search.
    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let next = match (self.picked, forward) {
            (Some(hit), true) => hit + 1,
            (Some(hit), false) => hit.saturating_sub(1),
            (None, _) => 0,
        };
        if next >= self.found.hits.len() {
            return;
        }
        self.picked = Some(next);
        if let Some(row) = self.rows.iter().position(|row| *row == Row::Hit(next)) {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        cx.notify();
    }
}

/// Each file's row, followed by its hits' rows.
fn rows(found: &Found) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut at = 0;
    while let Some(first) = found.hits.get(at) {
        let count = found.hits[at..]
            .iter()
            .take_while(|hit| hit.path == first.path)
            .count();
        rows.push(Row::File { first: at, count });
        rows.extend((at..at + count).map(Row::Hit));
        at += count;
    }
    rows
}

impl Focusable for SearchPage {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<SplitMoved> for SearchPage {}

impl SearchPage {
    pub fn set_splits(&mut self, splits: Splits) {
        self.kept_splits = splits;
    }

    /// Whether a result is open beside the list.
    pub fn has_file(&self, cx: &gpui_kit::App) -> bool {
        !self.editor.read(cx).is_empty()
    }
}

impl Render for SearchPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The results have it all until one is open beside them.
        if !self.has_file(cx) {
            return self.render_results(cx).into_any_element();
        }
        let width = self.kept_splits.get(Split::Results);
        let width = width.map_or(window.rem_size() * LIST_WIDTH_REMS, px);
        h_resizable("search-page")
            .with_state(&self.split)
            .child(
                resizable_panel()
                    .size(width)
                    .fixed()
                    .child(self.render_results(cx)),
            )
            .child(
                resizable_panel().child(
                    v_flex()
                        .id("search-editor")
                        .test_support()
                        .size_full()
                        .child(self.editor.clone()),
                ),
            )
            .on_resize(SidePanel::follow_split(Split::Results, 0, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vortex_project::Hit;

    fn hit(path: &str) -> Hit {
        Hit {
            path: path.into(),
            line: 0,
            text: String::new(),
            column: 0,
            matches: Vec::new(),
        }
    }

    #[test]
    fn hits_are_grouped_under_their_file() {
        let found = Found {
            hits: vec![hit("a"), hit("a"), hit("b")],
            ..Found::default()
        };
        let expected = [
            Row::File { first: 0, count: 2 },
            Row::Hit(0),
            Row::Hit(1),
            Row::File { first: 2, count: 1 },
            Row::Hit(2),
        ];
        assert_eq!(rows(&found), expected);
    }
}
