//! Reading the patch the diff shows. A generated file's can have hundreds of
//! thousands of lines, so the window goes on meanwhile.

use gpui_kit::{AppContext as _, Context, component::diff::DiffFile};
use vortex_git::{Area, FilePatch};

use super::{GitPage, hunks};

struct Read {
    patch: String,
    files: Vec<DiffFile>,
    /// The patch again, when it can be taken apart.
    parts: Option<FilePatch>,
}

impl Read {
    /// `area` is the one the change picked is in.
    fn from(patch: anyhow::Result<String>, area: Option<Area>) -> Result<Self, String> {
        let patch = patch.map_err(|error| format!("Cannot read the diff: {error:#}"))?;
        let files = DiffFile::parse(&patch);
        let files = files.map_err(|error| format!("Cannot show the diff: {error}"))?;
        let parts = area.filter(|area| hunks::can_part(*area));
        Ok(Self {
            parts: parts.and_then(|_| FilePatch::parse(&patch)),
            patch,
            files,
        })
    }
}

impl GitPage {
    /// Shows the patch `read` gives, once it is there.
    pub(super) fn load_diff(
        &mut self,
        read: impl FnOnce() -> anyhow::Result<String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let area = self.selected.as_ref().map(|change| change.area);
        let read = cx.background_spawn(async move { Read::from(read(), area) });
        self.diff_load = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| this.show_diff(read, cx));
        }));
    }

    fn show_diff(&mut self, read: Result<Read, String>, cx: &mut Context<Self>) {
        let same = match (&self.patch, &read) {
            (Some(Ok(shown)), Ok(read)) => *shown == read.patch,
            (Some(Err(shown)), Err(error)) => shown == error,
            _ => false,
        };
        if same {
            return;
        }
        self.parts = None;
        self.patch = Some(read.map(|read| {
            self.diff.update(cx, |diff, cx| {
                diff.set_selected_lines(None, cx);
                diff.set_files(read.files, cx);
            });
            self.parts = read.parts;
            read.patch
        }));
        self.read_pictures(cx);
        cx.notify();
    }
}
