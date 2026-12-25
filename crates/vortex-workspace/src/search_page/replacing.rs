//! Replacing what was found, in one file or in all, and putting it back.

use std::path::PathBuf;

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Window,
    component::{WindowExt as _, notification::Notification},
};
use vortex_chat::{
    Quote,
    alert::{self, Choice},
};
use vortex_project::Replaced;

use super::{Row, SearchPage, results::count};

/// More than this would fill the conversation; the agent can search itself.
const MAX_QUOTED: usize = 200;

impl SearchPage {
    /// Why nothing can be replaced now, if so.
    pub(super) fn no_replacing(&self) -> Option<&'static str> {
        if self.found.hits.is_empty() || self.running.is_some() || self.trouble.is_some() {
            Some("Nothing found to replace")
        } else if self.found.truncated {
            Some("Too many results to replace at once: search for less")
        } else {
            None
        }
    }

    /// The files with results, as they are listed.
    fn found_in(&self) -> Vec<PathBuf> {
        let files = self.rows.iter().filter_map(|row| match row {
            Row::File { first, .. } => Some(self.found.hits[*first].path.clone()),
            Row::Hit(_) => None,
        });
        files.collect()
    }

    pub(super) fn ask_to_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(with) = self
            .boxes
            .with(cx)
            .filter(|_| self.no_replacing().is_none())
        else {
            return;
        };
        let files = self.found_in();
        let results = count(self.found.matches, "result");
        let title = format!("Replace {results} in {}?", count(files.len(), "file"));
        let said = if with.is_empty() {
            "They are taken out. Undo Replace puts them back.".to_owned()
        } else {
            format!("Each becomes “{with}”. Undo Replace puts them back.")
        };
        let view = cx.entity().downgrade();
        let replace = Choice::new("ok", "Replace All", move |window, cx| {
            let files = files.clone();
            let _ = view.update(cx, |this, cx| this.replace_in(files, window, cx));
        });
        let choices = vec![Choice::cancel("cancel"), replace.main()];
        alert::ask(title, said, choices, window, cx);
    }

    /// Replaces in `files`, but for those with unsaved changes, which the
    /// user is told of.
    pub(super) fn replace_in(
        &mut self,
        mut files: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(finder), Some(with)) = (self.finder.clone(), self.boxes.with(cx)) else {
            return;
        };
        let unsaved = self.unsaved_among(&mut files, cx);
        if !unsaved.is_empty() {
            let told = format!(
                "Not replaced in {}, which has unsaved changes.",
                unsaved.join(", ")
            );
            window.push_notification(Notification::warning(told), cx);
        }
        let root = self.root.clone();
        let done =
            cx.background_spawn(
                async move { vortex_project::replace(&root, &files, &finder, &with) },
            );
        cx.spawn_in(window, async move |this, cx| {
            let done = done.await;
            let _ = this.update_in(cx, |this, window, cx| this.on_replaced(done, window, cx));
        })
        .detach();
    }

    fn on_replaced(
        &mut self,
        (replaced, all): (Vec<Replaced>, anyhow::Result<()>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replaced.extend(replaced);
        if let Err(error) = all {
            window.push_notification(Notification::error(format!("{error:#}")), cx);
        }
        self.search(cx);
    }

    /// Takes the files with unsaved changes out of `files`; their names.
    fn unsaved_among(&self, files: &mut Vec<PathBuf>, cx: &Context<Self>) -> Vec<String> {
        let open = self
            .editors
            .iter()
            .flat_map(|editor| editor.read(cx).unsaved(cx));
        let unsaved: Vec<PathBuf> = open
            .filter_map(|document| {
                let path = document.read(cx).path()?.strip_prefix(&self.root).ok()?;
                Some(path.to_path_buf())
            })
            .collect();
        let left = files.extract_if(.., |file| unsaved.contains(file));
        left.map(|file| vortex_sys::slashed(&file)).collect()
    }

    pub(super) fn undo_replacing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let replaced: Vec<Replaced> = std::mem::take(&mut self.replaced);
        let root = self.root.clone();
        // The last first: one file can have been replaced in twice.
        let undone = cx.background_spawn(async move {
            let newest_first: Vec<Replaced> = replaced.into_iter().rev().collect();
            vortex_project::undo(&root, &newest_first)
        });
        cx.spawn_in(window, async move |this, cx| {
            let left = undone.await;
            let _ = this.update_in(cx, |this, window, cx| this.on_undone(&left, window, cx));
        })
        .detach();
    }

    fn on_undone(&mut self, left: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        if !left.is_empty() {
            let names: Vec<String> = left.iter().map(|path| vortex_sys::slashed(path)).collect();
            let told = format!("Changed since, so left as it is: {}", names.join(", "));
            window.push_notification(Notification::warning(told), cx);
        }
        self.search(cx);
    }

    /// Puts what was found with the message being written in the chat.
    pub(super) fn add_to_message(&mut self, cx: &mut Context<Self>) {
        let query = self.boxes.query(cx).text;
        let lines = self.found.hits.iter().take(MAX_QUOTED).map(|hit| {
            let path = vortex_sys::slashed(&hit.path);
            format!("{path}:{}: {}", hit.line + 1, hit.text)
        });
        let lines: Vec<String> = lines.collect();
        let of = if lines.len() < self.found.hits.len() {
            format!("the first {MAX_QUOTED} of {}", self.found.hits.len())
        } else {
            "every one".to_owned()
        };
        cx.emit(Quote {
            title: format!("Search: {query}"),
            from: format!("Lines of the project that match `{query}`, {of}"),
            text: lines.join("\n"),
        });
    }
}
