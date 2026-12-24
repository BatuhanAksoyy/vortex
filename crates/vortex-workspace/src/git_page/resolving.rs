//! Marking a conflicted file as resolved while git's conflict markers are
//! still in it, which would commit them: asked first.

use std::path::Path;

use gpui_kit::{
    Context, Window,
    component::{WindowExt as _, button::ButtonVariant},
};
use vortex_git::{Area, Change};

use super::GitPage;

/// What the question says of the conflicts left in `changes`, files of the
/// repository at `root`; `None` when none is.
pub(super) fn still_marked(root: &Path, changes: &[Change]) -> Option<String> {
    let conflicted = changes.iter().filter(|c| c.area == Area::Conflicted);
    let marked: Vec<(String, usize)> = conflicted
        .filter_map(|change| {
            let text = std::fs::read_to_string(root.join(&change.path)).ok()?;
            let count = vortex_git::conflict_markers(&text);
            (count > 0).then(|| (vortex_sys::slashed(&change.path), count))
        })
        .collect();
    let left = "Marking it resolved commits both sides with the <<<<<<< and >>>>>>> lines.";
    match marked.as_slice() {
        [] => None,
        [(path, 1)] => Some(format!("1 conflict is still in {path}. {left}")),
        [(path, count)] => Some(format!("{count} conflicts are still in {path}. {left}")),
        more => Some(format!(
            "{} files still have conflicts in them. Marking them resolved commits both sides \
             with the <<<<<<< and >>>>>>> lines.",
            more.len()
        )),
    }
}

impl GitPage {
    pub(super) fn ask_resolved(
        marked: &str,
        changes: Vec<Change>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (view, marked) = (cx.entity().downgrade(), marked.to_owned());
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (view, changes) = (view.clone(), changes.clone());
            dialog
                .confirm()
                .title("Mark as resolved?")
                .description(marked.clone())
                .ok_text("Mark as Resolved")
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, window, cx| {
                    let changes = changes.clone();
                    let _ = view.update(cx, |this, cx| this.stage_now(changes, window, cx));
                    true
                })
        });
    }
}
