//! Writing an edited file, without losing what an agent or another program
//! wrote to it since it was read.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, Task, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
        input::Rope,
        notification::Notification,
    },
};

use super::{
    Saved,
    document::Document,
    reading::{read_text, write_text},
};

/// How the file on disk stands to the text about to replace it.
enum OnDisk {
    /// As it was read, or gone.
    AsKnown,
    /// Changed elsewhere than the text; this holds both changes.
    Merged(String),
    /// Changed where the text was too. Holds what is there.
    Clashes(String),
}

/// Compares the file at `path`, read as `known`, with the `text` to write.
fn on_disk(path: &Path, known: &str, text: &str) -> OnDisk {
    let Ok(disk) = read_text(path) else {
        return OnDisk::AsKnown;
    };
    if same_lines(&disk, known) || same_lines(&disk, text) {
        return OnDisk::AsKnown;
    }
    match vortex_git::merge_texts(known, text, &disk) {
        Some(merged) => OnDisk::Merged(merged),
        None => OnDisk::Clashes(disk),
    }
}

/// Whether the file at `path` still holds what was read from it.
pub(super) fn unchanged(path: &Path, known: &str) -> bool {
    read_text(path).is_ok_and(|disk| same_lines(&disk, known))
}

fn same_lines(one: &str, other: &str) -> bool {
    one.lines().eq(other.lines())
}

impl Document {
    /// Writes the text to disk; whether it was written. With the same lines
    /// changed there meanwhile, the user is asked and nothing is.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let Some(path) = self.text_path() else {
            window.push_notification(Notification::warning("This document is read-only."), cx);
            return Task::ready(false);
        };
        let (text, known) = (self.text(cx), self.known().clone());
        let compared = text.clone();
        let look = cx.background_spawn(async move {
            on_disk(&path, &known.to_string(), &compared.to_string())
        });
        cx.spawn_in(window, async move |this, cx| {
            let found = look.await;
            let write = this.update_in(cx, |this, window, cx| match found {
                OnDisk::AsKnown => this.write(text, window, cx),
                OnDisk::Merged(merged) => this.save_merged(&text, &merged, window, cx),
                OnDisk::Clashes(disk) => {
                    this.ask_which(disk, window, cx);
                    Task::ready(false)
                }
            });
            match write {
                Ok(write) => write.await,
                Err(_) => false,
            }
        })
    }

    fn save_merged(
        &mut self,
        text: &Rope,
        merged: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        if self.text(cx) != *text {
            // Typed on meanwhile, which the merged text does not have.
            return self.save(window, cx);
        }
        self.replace_text(merged, window, cx);
        let kept = format!(
            "{} had changed on disk. Your changes and those are both kept.",
            self.title()
        );
        window.push_notification(Notification::info(kept), cx);
        self.write(self.text(cx), window, cx)
    }

    fn write(&self, text: Rope, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let Some(path) = self.text_path() else {
            return Task::ready(false);
        };
        let written = text.clone();
        let write = cx.background_spawn(async move { write_text(&path, &text.to_string()) });
        cx.spawn_in(window, async move |this, cx| {
            let result = write.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(()) => {
                    this.saved_as(written, cx);
                    cx.emit(Saved);
                    true
                }
                Err(error) => {
                    let message = format!("Save failed: {error}");
                    window.push_notification(Notification::error(message), cx);
                    false
                }
            })
            .unwrap_or(false)
        })
    }

    fn take_disk(&mut self, disk: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text(disk, window, cx);
        self.saved_as(self.text(cx), cx);
    }

    fn keep_mine(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.write(self.text(cx), window, cx).detach();
    }

    /// The file holds `disk`, which changed the same lines as the user.
    fn ask_which(&self, disk: String, window: &mut Window, cx: &mut Context<Self>) {
        let (title, view) = (self.title().clone(), cx.entity().downgrade());
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (mine, theirs, disk) = (view.clone(), view.clone(), disk.clone());
            let take = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                window.close_dialog(cx);
                let _ = theirs.update(cx, |this, cx| this.take_disk(&disk, window, cx));
            };
            let keep = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                window.close_dialog(cx);
                let _ = mine.update(cx, |this, cx| this.keep_mine(window, cx));
            };
            let cancel = Button::new("cancel-save").label("Cancel");
            let footer = DialogFooter::new()
                .child(
                    Button::new("take-disk")
                        .label("Use the File on Disk")
                        .on_click(take),
                )
                .child(cancel.on_click(|_, window, cx| window.close_dialog(cx)))
                .child(
                    Button::new("keep-mine")
                        .primary()
                        .label("Keep Mine")
                        .on_click(keep),
                );
            alert
                .title(format!("{title} has also changed on disk"))
                .description(
                    "An agent or another program changed lines that you changed too. Keeping \
                     one version loses the other's changes to the file.",
                )
                .footer(footer)
        });
    }
}
