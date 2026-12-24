//! The tabs of a pane as they are kept for the next start.

use std::path::PathBuf;

use gpui_kit::{App, AppContext as _, AsyncWindowContext, WeakEntity};
use serde::{Deserialize, Serialize};

use super::{EditorPane, Keyboard, Request, reading::read_opened};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeptTabs {
    files: Vec<KeptTab>,
    /// The file shown.
    active: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct KeptTab {
    path: PathBuf,
    /// The line the cursor is in, from 0.
    line: u32,
}

impl EditorPane {
    pub fn kept_tabs(&self, cx: &App) -> KeptTabs {
        let files = self.documents().filter_map(|document| {
            let document = document.read(cx);
            Some(KeptTab {
                path: document.path()?.to_path_buf(),
                line: document.spot(cx).line,
            })
        });
        KeptTabs {
            files: files.collect(),
            active: self.active_path(cx).map(PathBuf::from),
        }
    }
}

/// Opens in `pane` the files of `tabs` that are still there, and shows the
/// one that was shown. The keyboard stays where it is.
pub async fn open_kept(pane: &WeakEntity<EditorPane>, tabs: KeptTabs, cx: &mut AsyncWindowContext) {
    let mut files = tabs.files;
    // Opened last, so that it is the one shown.
    let active = files
        .iter()
        .position(|file| tabs.active.as_ref() == Some(&file.path));
    for file in &files {
        let path = file.path.clone();
        let read = cx.background_spawn(async move { read_opened(&path) }).await;
        let Ok(read) = read else {
            continue;
        };
        let _ = pane.update_in(cx, |pane, window, cx| {
            pane.add_file(&request(file), read, window, cx);
        });
    }
    let Some(active) = active else {
        return;
    };
    let active = files.swap_remove(active);
    let _ = pane.update_in(cx, |pane, window, cx| {
        pane.show_open(&request(&active), window, cx);
    });
}

fn request(file: &KeptTab) -> Request {
    Request {
        keyboard: Keyboard::LeftWhereItIs,
        // A first line may be what a new file starts in, or a picture.
        ..Request::at(file.path.clone(), Some(file.line).filter(|line| *line > 0))
    }
}
