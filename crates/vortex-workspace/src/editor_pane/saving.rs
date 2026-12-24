//! Writing an edited file, without losing what an agent or another program
//! wrote to it since it was read.

use std::path::Path;

use gpui_kit::{
    App, AppContext as _, Context, Task, Window,
    component::{WindowExt as _, input::Rope, notification::Notification},
};
use vortex_chat::alert::{self, Choice};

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
    /// Writes the text to disk; whether nothing is left unsaved. With the
    /// same lines changed there meanwhile, that is up to the user's answer.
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
                OnDisk::Clashes(disk) => this.ask_which(disk, window, cx),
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

    /// The file holds `disk`, which changed the same lines as the user;
    /// whether the text was saved or let go, once the user said which.
    fn ask_which(&self, disk: String, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let (said, answer) = async_channel::bounded(1);
        let give = move |keep: Option<bool>| {
            let said = said.clone();
            move |_: &mut Window, _: &mut App| {
                let _ = said.try_send(keep);
            }
        };
        let take = Choice::new("take-disk", "Use the File on Disk", give(Some(false)));
        let keep = Choice::new("keep-mine", "Keep Mine", give(Some(true)));
        let cancel = Choice::new("cancel-save", "Cancel", give(None));
        alert::ask(
            format!("{} has also changed on disk", self.title()),
            "An agent or another program changed lines that you changed too. Keeping one \
             version loses the other's changes to the file.",
            // Either loses something, so Enter gives neither.
            vec![take, cancel, keep],
            window,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            // Put away with Escape, nothing is said.
            let write = match answer.recv().await {
                Ok(Some(true)) => {
                    this.update_in(cx, |this, window, cx| this.write(this.text(cx), window, cx))
                }
                Ok(Some(false)) => this.update_in(cx, |this, window, cx| {
                    this.take_disk(&disk, window, cx);
                    Task::ready(true)
                }),
                _ => return false,
            };
            match write {
                Ok(write) => write.await,
                Err(_) => false,
            }
        })
    }
}
