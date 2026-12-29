//! The Search page, which the side panel shows beside the chats: text found
//! in the project's files beside the editor, which opens a hit at its line,
//! and replaced in them.

mod boxes;
mod replacing;
mod results;

use std::{
    collections::HashSet,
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
    AnyElement, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollStrategy, Task,
    TestSupportExt, UniformListScrollHandle, Window,
    component::{
        resizable::{ResizableState, h_resizable, resizable_panel},
        v_flex,
    },
    div, px,
};
use vortex_chat::Quote;
use vortex_project::{Finder, Found, Replaced};

use crate::{
    editor_pane::{EditorPane, Spot},
    one_side::{OneSide, Side},
    side_panel::{SidePanel, Split, SplitMoved, Splits},
};
use boxes::Boxes;

const LIST_WIDTH_REMS: f32 = 20.0;
/// Typing faster than this searches once, at the end.
const TYPING: Duration = Duration::from_millis(250);

/// A row of the results: a file, then its hits unless it is folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    File { first: usize, count: usize },
    Hit(usize),
}

pub struct SearchPage {
    root: PathBuf,
    editor: Entity<EditorPane>,
    /// Every editor of the project, whose unsaved files are not replaced in.
    editors: [Entity<EditorPane>; 2],
    files: Arc<[PathBuf]>,
    boxes: Boxes,
    /// What the results are of; `None` before there are any.
    finder: Option<Arc<Finder>>,
    /// Why what is typed cannot be looked for.
    trouble: Option<String>,
    found: Found,
    rows: Vec<Row>,
    folded: HashSet<PathBuf>,
    /// The hit last opened or gone to with the arrows, which Enter opens.
    picked: Option<usize>,
    /// The files last replaced in, until something else is looked for.
    replaced: Vec<Replaced>,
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
    results_hidden: bool,
    sides: OneSide,
}

impl SearchPage {
    pub fn new(
        root: PathBuf,
        editors: [Entity<EditorPane>; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            root,
            editor: editors[0].clone(),
            editors,
            files: Arc::from([]),
            boxes: Boxes::new(window, cx),
            finder: None,
            trouble: None,
            found: Found::default(),
            rows: Vec::new(),
            folded: HashSet::new(),
            picked: None,
            replaced: Vec::new(),
            running: None,
            typing: Task::ready(()),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            split: cx.new(|_| ResizableState::default()),
            kept_splits: Splits::default(),
            results_hidden: false,
            sides: OneSide::default(),
        }
    }

    /// The files to look through, as the project lists them.
    pub fn set_files(&mut self, files: Arc<[PathBuf]>) {
        self.files = files;
    }

    fn search_soon(&mut self, cx: &mut Context<Self>) {
        // What is listed is no longer what is asked for.
        self.picked = None;
        self.replaced.clear();
        self.typing = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING).await;
            let _ = this.update(cx, Self::search);
        });
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        if let Some((_, stop)) = self.running.take() {
            stop.store(true, Ordering::Relaxed);
        }
        let finder = match Finder::new(&self.boxes.query(cx)) {
            Ok(finder) => finder.map(Arc::new),
            Err(error) => {
                self.trouble = Some(format!("{error:#}"));
                cx.notify();
                return;
            }
        };
        self.trouble = None;
        self.finder.clone_from(&finder);
        let Some(finder) = finder else {
            self.show(Found::default(), cx);
            return;
        };
        let (root, files) = (self.root.clone(), self.files.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let found =
            cx.background_spawn(
                async move { vortex_project::search(&root, &files, &finder, &stopped) },
            );
        let task = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| this.show(found, cx));
        });
        self.running = Some((task, stop));
        cx.notify();
    }

    fn show(&mut self, found: Found, cx: &mut Context<Self>) {
        self.running = None;
        self.rows = rows(&found, &self.folded);
        self.found = found;
        self.picked = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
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
        self.sides.bring(Side::Detail);
        self.editor.update(cx, |editor, cx| {
            editor.open_at(path, Some(spot), window, cx);
        });
        cx.notify();
    }

    /// Goes to the hit after the picked one, or before it, past folded
    /// files. The keyboard stays in the box, so typing goes on with the
    /// search.
    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let hits = self.rows.iter().enumerate();
        let mut hits = hits.filter_map(|(at, row)| match row {
            Row::Hit(hit) => Some((at, *hit)),
            Row::File { .. } => None,
        });
        let next = match (self.picked, forward) {
            (None, _) => hits.next(),
            (Some(picked), true) => hits.find(|(_, hit)| *hit > picked),
            (Some(picked), false) => hits.take_while(|(_, hit)| *hit < picked).last(),
        };
        if let Some((row, hit)) = next {
            self.picked = Some(hit);
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn toggle_folded(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.folded.remove(&path) {
            self.folded.insert(path);
        }
        self.rows = rows(&self.found, &self.folded);
        cx.notify();
    }
}

/// Each file's row, followed by its hits' rows.
fn rows(found: &Found, folded: &HashSet<PathBuf>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut at = 0;
    while let Some(first) = found.hits.get(at) {
        let count = found.hits[at..]
            .iter()
            .take_while(|hit| hit.path == first.path)
            .count();
        rows.push(Row::File { first: at, count });
        if !folded.contains(&first.path) {
            rows.extend((at..at + count).map(Row::Hit));
        }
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
impl EventEmitter<Quote> for SearchPage {}

impl SearchPage {
    pub fn set_splits(&mut self, splits: Splits) {
        self.kept_splits = splits;
    }

    /// Goes between the results and the editor; `false` when both show.
    pub fn flip_sides(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.sides.flip(cx)
    }

    /// Puts away the results, leaving the editor, as the side panel keeps it.
    pub fn hide_results(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if self.results_hidden != hidden {
            self.results_hidden = hidden;
            cx.notify();
        }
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
        let shown = match self.sides.alone(cx) {
            Some(Side::List) => self.render_results(cx).into_any_element(),
            Some(Side::Detail) => self.render_editor().into_any_element(),
            None => self.render_both(window, cx),
        };
        div()
            .relative()
            .size_full()
            .child(self.sides.measure(cx.entity_id()))
            .child(shown)
            .into_any_element()
    }
}

impl SearchPage {
    fn render_editor(&self) -> impl IntoElement + use<> {
        v_flex()
            .id("search-editor")
            .test_support()
            .size_full()
            .child(self.editor.clone())
    }

    fn render_both(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let results = (!self.results_hidden).then(|| self.render_results(cx));
        let width = self.kept_splits.get(Split::Results);
        let width = width.map_or(window.rem_size() * LIST_WIDTH_REMS, px);
        h_resizable("search-page")
            .with_state(&self.split)
            .child(
                resizable_panel()
                    .size(width)
                    .fixed()
                    .visible(!self.results_hidden)
                    .children(results),
            )
            .child(resizable_panel().child(self.render_editor()))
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
        assert_eq!(rows(&found, &HashSet::new()), expected);
        let folded = HashSet::from(["a".into()]);
        assert_eq!(
            rows(&found, &folded),
            [expected[0], expected[3], expected[4]]
        );
    }
}
