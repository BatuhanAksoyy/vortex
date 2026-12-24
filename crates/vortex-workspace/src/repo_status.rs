//! The project's git status, which the Git page lists and the Files page
//! marks its tree with.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use gpui_kit::{AppContext as _, Context, EventEmitter, Hsla, Task, component::Theme};
use vortex_git::{Kind, Status};

use crate::missing_session::not_available;

/// The status was read again. Files may differ though the status does not.
pub struct StatusRead;

pub struct RepoStatus {
    project: PathBuf,
    /// `None` until the first reading; an error when the folder is not a
    /// repository or `git` cannot run.
    reading: Option<Result<Status, String>>,
    marks: HashMap<PathBuf, Kind>,
    load: Option<Task<()>>,
}

impl EventEmitter<StatusRead> for RepoStatus {}

impl RepoStatus {
    pub fn new(project: PathBuf) -> Self {
        Self {
            project,
            reading: None,
            marks: HashMap::new(),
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
            if !project.is_dir() {
                anyhow::bail!("{}", not_available(&project));
            }
            let status = vortex_git::status(&project).context("Cannot read the repository");
            status.map(|status| (status.marks(), status))
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            let reading = read.await;
            let _ = this.update(cx, |this, cx| this.show(reading, only_changes, cx));
        }));
    }

    fn show(
        &mut self,
        reading: anyhow::Result<(HashMap<PathBuf, Kind>, Status)>,
        only_changes: bool,
        cx: &mut Context<Self>,
    ) {
        let (marks, reading) = match reading {
            Ok((marks, status)) => (marks, Ok(status)),
            Err(error) => (HashMap::new(), Err(format!("{error:#}"))),
        };
        if only_changes && self.reading.as_ref() == Some(&reading) {
            return;
        }
        self.marks = marks;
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

    /// Whether the folder was found to be in no repository.
    pub fn is_missing(&self) -> bool {
        let failed = self.reading.as_ref().and_then(|read| read.as_ref().err());
        failed.is_some_and(|error| error.contains("not a git repository"))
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
