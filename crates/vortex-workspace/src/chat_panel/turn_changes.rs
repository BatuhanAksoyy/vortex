//! What the chat's last turn changed in its project, over the chat: the
//! files with their lines, the way to look at them, and to put them back
//! as they were before it.

mod whose;

use std::{path::PathBuf, sync::Arc, time::Instant};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, Task, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Disableable as _, Icon, IconName, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        notification::Notification,
        v_flex,
    },
    div,
};
use vortex_chat::{
    alert,
    scale::{ScaledButton as _, ScaledIcon as _, ScaledText as _},
};
use vortex_git::{ChangedFile, Checkpoint, Checkpoints, Counts, Undone};

use super::{ChatPanel, ChatPanelEvent};
use crate::{git_page::line_counts, project::ProjectEvent, repo_status::RepoStatus};
use whose::Hands;

/// Turns past the last which can still be undone, one after another.
const KEPT: usize = 20;
/// Files named before the rest are only counted.
const NAMED: usize = 12;

#[derive(Default)]
pub(super) struct TurnChanges {
    points: Option<Arc<Checkpoints>>,
    /// The project as the running turn found it.
    started: Option<(Instant, Task<anyhow::Result<Checkpoint>>)>,
    /// The turns that changed files, oldest first.
    done: Vec<Turn>,
    /// The ones undone, which can be done again; the last one first.
    undone: Vec<Turn>,
    /// The files are listed.
    open: bool,
    /// Put away until another turn changes something.
    hidden: bool,
    reading: Option<Task<()>>,
    /// Files are being put back.
    writing: Option<Task<()>>,
}

#[derive(Clone)]
struct Turn {
    before: Checkpoint,
    after: Checkpoint,
    files: Vec<ChangedFile>,
    /// Those of the files that somebody else may have changed.
    doubtful: Vec<PathBuf>,
}

/// Which way a turn's files are put.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Undo,
    Redo,
}

impl TurnChanges {
    /// The turn the strip tells of, and whether it was undone.
    fn shown(&self) -> Option<(&Turn, bool)> {
        if self.hidden {
            return None;
        }
        let undone = self.undone.last().map(|turn| (turn, true));
        undone.or_else(|| self.done.last().map(|turn| (turn, false)))
    }

    fn next(&self, way: Way) -> Option<&Turn> {
        match way {
            Way::Undo => self.done.last(),
            Way::Redo => self.undone.last(),
        }
    }

    fn went(&mut self, way: Way) {
        let (from, to) = match way {
            Way::Undo => (&mut self.done, &mut self.undone),
            Way::Redo => (&mut self.undone, &mut self.done),
        };
        to.extend(from.pop());
    }

    fn add(&mut self, turn: Turn) {
        self.undone.clear();
        self.done.push(turn);
        let past = self.done.len().saturating_sub(KEPT);
        self.done.drain(..past);
        (self.open, self.hidden) = (false, false);
    }
}

impl ChatPanel {
    pub(super) fn turn_starts(&mut self, cx: &mut Context<Self>) {
        if self.changes.points.is_none() {
            self.changes.points = Checkpoints::new().ok().map(Arc::new);
        }
        let Some(points) = self.changes.points.clone() else {
            return;
        };
        let project = self.project.read(cx).root().to_path_buf();
        let read = cx.background_spawn(async move { points.take(&project) });
        self.changes.started = Some((Instant::now(), read));
        cx.notify();
    }

    pub(super) fn turn_ends(&mut self, cx: &mut Context<Self>) {
        let started = self.changes.started.take();
        let Some(((at, started), points)) = started.zip(self.changes.points.clone()) else {
            return;
        };
        let edits = self.project.read(cx).edits_since(at);
        let hands = Hands::new(edits, self.chat.entity_id());
        let read = cx.background_spawn(async move { read_turn(started.await?, &points, hands) });
        // A message that waited starts and may end a turn of its own while the
        // last one's files are still read.
        let earlier = self.changes.reading.take();
        self.changes.reading = Some(cx.spawn(async move |this, cx| {
            if let Some(earlier) = earlier {
                earlier.await;
            }
            // Outside a repository there is nothing to tell apart.
            let turn = read.await.ok().flatten();
            let _ = this.update(cx, |this, cx| this.turn_read(turn, cx));
        }));
        cx.notify();
    }

    fn turn_read(&mut self, turn: Option<Turn>, cx: &mut Context<Self>) {
        if let Some(turn) = turn {
            self.changes.add(turn);
        }
        cx.notify();
    }

    /// Puts the last turn's files back, or what was undone last again.
    fn put_back(&mut self, way: Way, anyway: bool, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.changes.next(way).cloned();
        let Some((turn, points)) = next.zip(self.changes.points.clone()) else {
            return;
        };
        let write = cx.background_spawn(async move {
            let (from, to) = match way {
                Way::Undo => (&turn.before, &turn.after),
                Way::Redo => (&turn.after, &turn.before),
            };
            points.undo(from, to, &turn.files, anyway)
        });
        self.changes.writing = Some(cx.spawn_in(window, async move |this, cx| {
            let undone = write.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.changes.writing = None;
                this.was_put_back(way, undone, window, cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn was_put_back(
        &mut self,
        way: Way,
        undone: anyhow::Result<Undone>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match undone {
            Ok(Undone::All) => {
                self.changes.went(way);
                let repo = self.project.read(cx).repo().clone();
                repo.update(cx, RepoStatus::refresh);
            }
            Ok(Undone::ChangedSince(files)) => {
                let names: Vec<String> = files.iter().map(|it| vortex_sys::slashed(it)).collect();
                let title = match names.len() {
                    1 => "A file was changed since".to_owned(),
                    count => format!("{count} files were changed since"),
                };
                let said = format!("{} would lose what was changed later.", names.join(", "));
                let panel = cx.entity().downgrade();
                let act = move |window: &mut Window, cx: &mut gpui_kit::App| {
                    let _ = panel.update(cx, |this, cx| this.put_back(way, true, window, cx));
                };
                alert::confirm(title, said, ("Put back anyway", act), window, cx);
            }
            Err(error) => {
                let said = format!("Nothing was put back: {error:#}");
                window.push_notification(Notification::error(said), cx);
            }
        }
    }

    /// Shows the turn's lines on the Git page.
    fn review_turn(&self, cx: &mut Context<Self>) {
        let next = self.changes.next(Way::Undo).cloned();
        let Some((turn, points)) = next.zip(self.changes.points.clone()) else {
            return;
        };
        let read = cx
            .background_spawn(async move { points.patch(&turn.before, &turn.after, &turn.files) });
        let page = self.project.read(cx).git_page().clone();
        cx.spawn(async move |this, cx| {
            let patch = read.await;
            page.update(cx, |page, cx| page.show_turn(patch, cx));
            let _ = this.update(cx, |_, cx| cx.emit(ChatPanelEvent::ReviewTurn));
        })
        .detach();
    }

    /// `None` until a turn changed something, and once put away.
    pub(super) fn render_turn(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (turn, undone) = self.changes.shown()?;
        let theme = cx.theme();
        let compact = self.chat.read(cx).is_compact();
        let counts = (!undone).then(|| line_counts(total(&turn.files), theme));
        let head = h_flex()
            .gap_2()
            .child(Icon::new(Lucide::FileDiff).in_row())
            .child(turn_title(turn, undone, compact, cx))
            .children(counts)
            .child(div().flex_1())
            .children(self.turn_buttons(undone, compact, cx))
            .child(
                Button::new("chat-turn-hide")
                    .ghost()
                    .control_icon(IconName::Close)
                    .tooltip("Hide")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.changes.hidden = true;
                        cx.notify();
                    })),
            );
        let files = self.changes.open.then(|| names(turn, cx));
        let strip = v_flex()
            .id("chat-turn")
            .test_support()
            .flex_none()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .text_caption()
            .text_color(theme.muted_foreground)
            .child(head)
            .children(files.into_iter().flatten());
        Some(strip.into_any_element())
    }

    fn turn_buttons(&self, undone: bool, compact: bool, cx: &Context<Self>) -> Vec<Button> {
        let busy = self.is_working(cx) || self.changes.writing.is_some();
        let button = |id, icon, label: &'static str, way| {
            Button::new(id)
                .ghost()
                .control_fitted(icon, label, compact)
                .disabled(busy)
                .when(busy, |button| button.tooltip("Once the turn ends"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.put_back_asking(way, window, cx);
                }))
        };
        if undone {
            return vec![button("chat-turn-redo", Lucide::Redo2, "Redo", Way::Redo)];
        }
        let review = Button::new("chat-turn-review")
            .ghost()
            .control_fitted(Lucide::Eye, "Review", compact)
            .on_click(cx.listener(|this, _, _, cx| this.review_turn(cx)));
        vec![
            review,
            button("chat-turn-undo", Lucide::Undo2, "Undo", Way::Undo),
        ]
    }
}

/// What the turn that started at `before` changed, if anything. A branch
/// checked out meanwhile changed files too, so then nothing is told.
fn read_turn(
    before: Checkpoint,
    points: &Checkpoints,
    hands: Hands,
) -> anyhow::Result<Option<Turn>> {
    let after = points.take(before.root())?;
    let mut files = points.changed(&before, &after)?;
    let doubtful = hands.real().sort(before.root(), &mut files);
    let told = !files.is_empty() && !before.left_branch(&after);
    Ok(told.then_some(Turn {
        before,
        after,
        files,
        doubtful,
    }))
}

/// How many files, which lists them when clicked.
fn turn_title(
    turn: &Turn,
    undone: bool,
    compact: bool,
    cx: &Context<ChatPanel>,
) -> impl IntoElement + use<> {
    let files = match turn.files.len() {
        1 => "1 file".to_owned(),
        count => format!("{count} files"),
    };
    let said = match (undone, compact) {
        (true, _) => format!("Undid the changes to {files}"),
        (false, true) => files,
        (false, false) => format!("The turn changed {files}"),
    };
    div()
        .id("chat-turn-files")
        .test_support()
        .aria_label(SharedString::from(said.clone()))
        .min_w_0()
        .truncate()
        .cursor_pointer()
        .text_color(cx.theme().foreground)
        .child(said)
        .on_click(cx.listener(|this, _, _, cx| {
            this.changes.open = !this.changes.open;
            cx.notify();
        }))
}

fn total(files: &[ChangedFile]) -> Counts {
    let mut total = Counts::default();
    for counts in files.iter().filter_map(|file| file.counts) {
        total.added += counts.added;
        total.removed += counts.removed;
    }
    total
}

/// The files, each with its lines, then how many more there are.
fn names(turn: &Turn, cx: &Context<ChatPanel>) -> Vec<AnyElement> {
    let theme = cx.theme();
    let named = turn.files.iter().enumerate().take(NAMED);
    let named = named.map(|(at, file)| {
        let counts = file.counts.map(|counts| line_counts(counts, theme));
        let path = turn.before.root().join(&file.path);
        h_flex()
            .gap_2()
            .pl_6()
            .child(
                div()
                    .id(("chat-turn-file", at))
                    .test_support()
                    .min_w_0()
                    .truncate()
                    .cursor_pointer()
                    .hover(|name| name.text_color(theme.foreground))
                    .child(vortex_sys::slashed(&file.path))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let opened = ProjectEvent::OpenFile(path.clone());
                        this.project.update(cx, |_, cx| cx.emit(opened));
                    })),
            )
            .children(counts)
            .into_any_element()
    });
    let more = turn.files.len().saturating_sub(NAMED);
    let more = (more > 0).then(|| {
        let said = format!("and {more} more");
        div().pl_6().child(said).into_any_element()
    });
    named.chain(more).collect()
}
