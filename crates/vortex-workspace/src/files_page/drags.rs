//! Dragging the tree's rows: a file into a folder, which moves it there, or
//! onto a chat, which attaches it as one dragged in from elsewhere.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    ExternalPaths, SharedString, WeakEntity, Window,
    component::{ActiveTheme as _, list::ListItem},
    div,
};

use super::FilesPage;

/// The name that goes with the pointer.
struct Dragged(SharedString);

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_2()
            .py_0p5()
            .text_sm()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .child(self.0.clone())
    }
}

/// `row` of the file or folder at `relative`, to be dragged and, a folder,
/// to be dropped into.
pub(super) fn row(
    row: ListItem,
    relative: &Path,
    folder: bool,
    root: &Path,
    page: &WeakEntity<FilesPage>,
) -> ListItem {
    let path = root.join(relative);
    let name = relative.file_name().unwrap_or(relative.as_os_str());
    let name = SharedString::from(name.to_string_lossy().into_owned());
    let dragged = ExternalPaths(std::iter::once(path.clone()).collect());
    let row = row.on_drag(dragged, move |_, _, _, cx| {
        cx.new(|_| Dragged(name.clone()))
    });
    if !folder {
        return row;
    }
    let page = page.clone();
    let (root, into) = (root.to_path_buf(), path.clone());
    row.can_drop(move |dragged, _, _| {
        let paths = dragged.downcast_ref::<ExternalPaths>();
        paths.is_some_and(|paths| movable(paths, &root, &into).is_some())
    })
    .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().drop_target))
    .on_drop(move |dragged: &ExternalPaths, window, cx| {
        let _ = page.update(cx, |page, cx| {
            if let Some(from) = movable(dragged, &page.root, &path) {
                FilesPage::ask_move(from.to_path_buf(), path.clone(), window, cx);
            }
        });
    })
}

/// The one file or folder of the project dragged, when it can go into
/// `folder`.
fn movable<'a>(dragged: &'a ExternalPaths, root: &Path, folder: &Path) -> Option<&'a Path> {
    let [path] = dragged.paths() else {
        return None;
    };
    let free = path.starts_with(root) && !folder.starts_with(path) && path.parent() != Some(folder);
    free.then_some(path.as_path())
}
