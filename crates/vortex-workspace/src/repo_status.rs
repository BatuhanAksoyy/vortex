//! The project's git status, which the Git page lists and the Files page
//! marks its tree with.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui_kit::{AppContext as _, Context, EventEmitter, Hsla, Task, component::Theme};
use vortex_git::{Commit, Kind, Status};

/// The status was read again. Files may differ though the status does not.
pub struct StatusRead;

/// How many commits a phone is told of.
const RECENT: usize = 15;

/// One reading of the repository.
struct Read {
    marks: HashMap<PathBuf, Kind>,
    status: Status,
    recent: Vec<Commit>,
}

pub struct RepoStatus {
    project: PathBuf,
    /// `None` until the first reading; an error when the folder is not a
    /// repository or `git` cannot run.
    reading: Option<Result<Status, String>>,
    marks: HashMap<PathBuf, Kind>,
    /// The newest commits, for a phone, which has no graph to read them in.
    recent: Vec<Commit>,
    load: Option<Task<()>>,
}

impl EventEmitter<StatusRead> for RepoStatus {}

impl RepoStatus {
    pub fn new(project: PathBuf) -> Self {
        Self {
            project,
            reading: None,
            marks: HashMap::new(),
            recent: Vec::new(),
            load: None,
        }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.read(false, cx);
    }

    /// Reads again as `refresh` does, but tells nobody when nothing is
    /// different: for reading on a timer, which must not reload the diff and
    /// the history every time.
    pub fn poll(&mut self, cx: &mut Context<Self>) {
        self.read(true, cx);
    }

    fn read(&mut self, only_changes: bool, cx: &mut Context<Self>) {
        let project = self.project.clone();
        let read = cx.background_spawn(async move {
            let status = vortex_git::status(&project)?;
            // A repository without commits, or a failing log, has none to show.
            let recent = vortex_git::log(&project, RECENT).unwrap_or_default();
            Ok(Read {
                marks: status.marks(),
                status,
                recent,
            })
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            let reading = read.await;
            let _ = this.update(cx, |this, cx| this.show(reading, only_changes, cx));
        }));
    }

    fn show(&mut self, reading: anyhow::Result<Read>, only_changes: bool, cx: &mut Context<Self>) {
        let (marks, recent, reading) = match reading {
            Ok(read) => (read.marks, read.recent, Ok(read.status)),
            Err(error) => (HashMap::new(), Vec::new(), Err(format!("{error:#}"))),
        };
        if only_changes && self.reading.as_ref() == Some(&reading) && self.recent == recent {
            return;
        }
        self.marks = marks;
        self.recent = recent;
        self.reading = Some(reading);
        cx.emit(StatusRead);
        cx.notify();
    }

    /// The project folder it reads.
    pub fn project(&self) -> &Path {
        &self.project
    }

    pub fn reading(&self) -> Option<&Result<Status, String>> {
        self.reading.as_ref()
    }

    /// The last reading, when it succeeded.
    pub fn status(&self) -> Option<&Status> {
        self.reading.as_ref()?.as_ref().ok()
    }

    /// The newest commits of the last reading.
    pub fn recent(&self) -> &[Commit] {
        &self.recent
    }

    /// How the file or folder at `path`, in the project, changed.
    pub fn mark(&self, path: &Path) -> Option<Kind> {
        self.marks.get(path).copied()
    }
}

pub fn kind_color(kind: Kind, theme: &Theme) -> Hsla {
    match kind {
        Kind::Added | Kind::Untracked => theme.success,
        Kind::Deleted | Kind::Conflicted => theme.danger,
        Kind::Modified | Kind::TypeChanged => theme.warning,
        Kind::Renamed | Kind::Copied => theme.info,
    }
}
