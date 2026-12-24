//! What the Files page had open, kept per project for the next start.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Context as _;
use gpui_kit::{Context, Subscription, Task, Window};
use serde::{Deserialize, Serialize};

use super::Project;
use crate::editor_pane::KeptTabs;

const FILE: &str = "open-files.json";
/// Going through files changes what is shown with each.
const SETTLED: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenFiles {
    /// The editor's tabs, and those of the one beside it.
    pub panes: [KeptTabs; 2],
    /// The folders open in the tree, below the project's.
    pub folders: BTreeSet<String>,
}

type ByProject = BTreeMap<PathBuf, OpenFiles>;

fn read(file: &Path) -> ByProject {
    let text = std::fs::read_to_string(file).ok();
    let kept = text.and_then(|text| serde_json::from_str(&text).ok());
    kept.unwrap_or_default()
}

/// Keeps `open` for `project`; the others' stay as they are.
fn write(file: &Path, project: &Path, open: OpenFiles) -> anyhow::Result<()> {
    let mut all = read(file);
    // A project deleted since is not coming back.
    all.retain(|folder, _| folder.is_dir());
    all.insert(project.to_path_buf(), open);
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
    }
    std::fs::write(file, serde_json::to_string_pretty(&all)?)
        .with_context(|| format!("cannot write {}", file.display()))
}

/// Where they are kept, and what is there.
pub(super) struct Keeping {
    file: PathBuf,
    last: OpenFiles,
    save: Option<Task<()>>,
    _watching: [Subscription; 2],
}

impl Project {
    /// Opens the files kept in the folder `data` for this project, and keeps
    /// what is open there from now on.
    pub fn keep_files_in(&mut self, data: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let file = data.join(FILE);
        let last = read(&file).remove(&self.root).unwrap_or_default();
        self.files_page.update(cx, |page, cx| {
            page.open_kept(last.clone(), window, cx);
        });
        self.keeping = Some(Keeping {
            file,
            last,
            save: None,
            _watching: [
                cx.observe(&self.files_page, |this, _, cx| this.keep_soon(cx)),
                cx.on_app_quit(|this, cx| {
                    this.keep_now(cx);
                    async {}
                }),
            ],
        });
    }

    fn keep_soon(&mut self, cx: &mut Context<Self>) {
        let settled = cx.background_executor().timer(SETTLED);
        let save = cx.spawn(async move |this, cx| {
            settled.await;
            let _ = this.update(cx, Self::keep_now);
        });
        if let Some(keeping) = &mut self.keeping {
            keeping.save = Some(save);
        }
    }

    fn keep_now(&mut self, cx: &mut Context<Self>) {
        // Not before those kept are open again, or they would be forgotten.
        let Some(open) = self.files_page.read(cx).to_keep(cx) else {
            return;
        };
        let Some(keeping) = &mut self.keeping else {
            return;
        };
        if keeping.last == open {
            return;
        }
        keeping.last = open.clone();
        if let Err(error) = write(&keeping.file, &self.root, open) {
            log::warn!("cannot keep which files are open: {error:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_project_keeps_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data").join(FILE);
        let open = |folder: &str| OpenFiles {
            folders: BTreeSet::from([folder.to_owned()]),
            ..OpenFiles::default()
        };
        let other = dir.path().join("other");
        std::fs::create_dir(&other).unwrap();
        write(&file, dir.path(), open("src")).unwrap();
        write(&file, &other, open("docs")).unwrap();
        let mut kept = read(&file);
        assert_eq!(kept.remove(dir.path()), Some(open("src")));
        assert_eq!(kept.remove(&other), Some(open("docs")));
        std::fs::write(&file, "{").unwrap();
        assert_eq!(read(&file), ByProject::new());
    }
}
