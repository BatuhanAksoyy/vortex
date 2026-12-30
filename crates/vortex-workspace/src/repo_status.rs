//! The project's git status, which the Git page lists and the Files page
//! marks its tree with.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui_kit::{AppContext as _, Context, EventEmitter, Hsla, Task, component::Theme};
use vortex_git::{Kind, Status, Trouble};

use crate::missing_session::not_available;

/// The status was read again. Files may differ though the status does not.
pub struct StatusRead;

/// Why the project's repository could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unread {
    /// `None` when the project's folder is not there.
    pub trouble: Option<Trouble>,
    /// In git's own words, except for a folder that is not there.
    pub said: String,
}

/// A repository of the project: the one it lies in, or one in a folder
/// below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    /// Its folder from the project's, when it is below that.
    pub below: PathBuf,
    pub status: Status,
}

impl Repository {
    /// `project` when it is not below it.
    fn name(&self) -> String {
        if self.below.as_os_str().is_empty() {
            let root = self.status.root.file_name().unwrap_or_default();
            root.to_string_lossy().into_owned()
        } else {
            vortex_sys::slashed(&self.below)
        }
    }

    fn marks(&self) -> impl Iterator<Item = (PathBuf, Kind)> + use<> {
        let below = self.below.clone();
        let marks = self.status.marks().into_iter();
        marks.map(move |(path, kind)| (below.join(path), kind))
    }
}

pub struct RepoStatus {
    project: PathBuf,
    /// `None` until the first reading. Never empty when it succeeded.
    reading: Option<Result<Vec<Repository>, Unread>>,
    /// The folder of the repository shown among several: the user picked it,
    /// or it was the first with work in it.
    picked: Option<PathBuf>,
    marks: HashMap<PathBuf, Kind>,
    /// The reading under way, and what is to be read once it ends: one on
    /// top of it would only slow it down.
    load: Option<Task<()>>,
    next: Option<Next>,
}

/// A reading asked for while another was under way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    /// Which tells nobody when nothing is different.
    Poll,
    Refresh,
}

impl EventEmitter<StatusRead> for RepoStatus {}

impl RepoStatus {
    pub fn new(project: PathBuf) -> Self {
        Self {
            project,
            reading: None,
            picked: None,
            marks: HashMap::new(),
            load: None,
            next: None,
        }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.read(Next::Refresh, cx);
    }

    /// Reads again as `refresh` does, but tells nobody when nothing is
    /// different: for reading on a timer, which must not reload the diff and
    /// the history every time.
    pub fn poll(&mut self, cx: &mut Context<Self>) {
        self.read(Next::Poll, cx);
    }

    fn read(&mut self, what: Next, cx: &mut Context<Self>) {
        if self.load.is_some() {
            // The one under way tells a poll all there is to know.
            if what == Next::Refresh {
                self.next = Some(what);
            }
            return;
        }
        let project = self.project.clone();
        let read = cx.background_spawn(async move { read(&project) });
        self.load = Some(cx.spawn(async move |this, cx| {
            let reading = read.await;
            let _ = this.update(cx, |this, cx| this.was_read(reading, what, cx));
        }));
    }

    fn was_read(
        &mut self,
        reading: Result<Vec<Repository>, Unread>,
        what: Next,
        cx: &mut Context<Self>,
    ) {
        self.load = None;
        self.show(reading, what == Next::Poll, cx);
        if let Some(next) = self.next.take() {
            self.read(next, cx);
        }
    }

    fn show(
        &mut self,
        reading: Result<Vec<Repository>, Unread>,
        only_changes: bool,
        cx: &mut Context<Self>,
    ) {
        if only_changes && self.reading.as_ref() == Some(&reading) {
            return;
        }
        let found = reading.iter().flatten();
        self.marks = found.flat_map(Repository::marks).collect();
        self.reading = Some(reading);
        self.stay();
        cx.emit(StatusRead);
        cx.notify();
    }

    /// Goes on showing the repository shown, once there is work in it, also
    /// when there comes to be some in one before it: what the user writes
    /// and presses is for the one they look at.
    fn stay(&mut self) {
        let Some(Ok(found)) = &self.reading else {
            return;
        };
        let is_there = |folder: &PathBuf| found.iter().any(|it| it.below == *folder);
        if !self.picked.as_ref().is_some_and(is_there) {
            let first = found.iter().find(|it| !it.status.changes.is_empty());
            self.picked = first.map(|it| it.below.clone());
        }
    }

    /// The project folder it reads.
    pub fn project(&self) -> &Path {
        &self.project
    }

    /// The status of the repository shown, once read.
    pub fn reading(&self) -> Option<Result<&Status, &Unread>> {
        let found = match self.reading.as_ref()? {
            Ok(found) => found,
            Err(unread) => return Some(Err(unread)),
        };
        let picked = self.picked.as_ref();
        let picked = picked.and_then(|picked| found.iter().find(|it| it.below == *picked));
        let shown = picked.or_else(|| found.first())?;
        Some(Ok(&shown.status))
    }

    /// The last reading, when it succeeded.
    pub fn status(&self) -> Option<&Status> {
        self.reading()?.ok()
    }

    /// Why the last reading failed.
    pub fn unread(&self) -> Option<&Unread> {
        self.reading()?.err()
    }

    /// The repositories to pick from: their folders, names and how many
    /// files changed in each. Empty when there is only one.
    pub fn choices(&self) -> Vec<(PathBuf, String, usize)> {
        let found = self.reading.iter().flatten().flatten();
        let choices: Vec<_> = found
            .map(|it| (it.below.clone(), it.name(), it.status.changes.len()))
            .collect();
        if choices.len() > 1 {
            choices
        } else {
            Vec::new()
        }
    }

    /// Shows the repository in `folder`, one of the choices.
    pub fn pick(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.picked = Some(folder);
        cx.emit(StatusRead);
        cx.notify();
    }

    /// How the file or folder at `path`, in the project, changed.
    pub fn mark(&self, path: &Path) -> Option<Kind> {
        self.marks.get(path).copied()
    }
}

/// The repository `project` lies in; with none, those below it.
fn read(project: &Path) -> Result<Vec<Repository>, Unread> {
    if !project.is_dir() {
        return Err(Unread {
            trouble: None,
            said: not_available(project),
        });
    }
    let error = match vortex_git::status(project) {
        Ok(status) => {
            let below = PathBuf::new();
            return Ok(vec![Repository { below, status }]);
        }
        Err(error) => error,
    };
    let trouble = Trouble::of(&error, project);
    if trouble == Trouble::NoRepository {
        let below = vortex_git::repositories_below(project).into_iter();
        let found: Vec<_> = below
            .filter_map(|below| {
                let status = vortex_git::status(&project.join(&below)).ok()?;
                Some(Repository { below, status })
            })
            .collect();
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Err(Unread {
        trouble: Some(trouble),
        said: format!("{error:#}"),
    })
}

pub fn kind_color(kind: Kind, theme: &Theme) -> Hsla {
    match kind {
        Kind::Added | Kind::Untracked => theme.success,
        Kind::Deleted | Kind::Conflicted => theme.danger,
        Kind::Modified | Kind::TypeChanged => theme.warning,
        Kind::Renamed | Kind::Copied => theme.info,
    }
}
