//! Writing an edited file, without losing what an agent or another program
//! wrote to it since it was read.

use std::{borrow::Cow, path::Path};

use gpui_kit::{
    App, AppContext as _, Context, Task, Window,
    component::{WindowExt as _, input::Rope, notification::Notification},
};
use vortex_chat::alert::{self, Choice};

use super::{
    Saved,
    disk::Disk,
    document::Document,
    reading::{read_text, write_text},
};

/// How the file on disk stands to the text about to replace it.
enum OnDisk {
    AsKnown,
    Gone,
    /// Changed elsewhere than the text; this holds both changes.
    Merged(String),
    /// Changed where the text was too. Holds what is there.
    Clashes(String),
    /// Something that is no text, or too much of it, is there now.
    Unreadable,
}

/// Compares the file at `path`, read as `known`, with the `text` to write.
fn on_disk(path: &Path, known: &str, text: &str) -> OnDisk {
    let Ok(disk) = read_text(path) else {
        return if path.exists() {
            OnDisk::Unreadable
        } else {
            OnDisk::Gone
        };
    };
    // Lines that only end otherwise now are not changed, and are to go on
    // ending as they do on disk.
    let ends = Ending::of(&disk).filter(|ends| Some(*ends) != Ending::of(known));
    let [known, text] = [known, text].map(|it| match ends {
        Some(ends) => ends.given_to(it),
        None => it.into(),
    });
    if same_lines(&disk, &known) || same_lines(&disk, &text) {
        return match ends {
            Some(_) => OnDisk::Merged(text.into_owned()),
            None => OnDisk::AsKnown,
        };
    }
    match vortex_git::merge_texts(&known, &text, &disk) {
        Some(merged) => OnDisk::Merged(merged),
        None => OnDisk::Clashes(disk),
    }
}

/// How the lines of a text end.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ending {
    Unix,
    Windows,
}

impl Ending {
    /// `None` for a text with both, and for one of a single line.
    fn of(text: &str) -> Option<Self> {
        let all = text.matches('\n').count();
        match text.matches("\r\n").count() {
            _ if all == 0 => None,
            0 => Some(Self::Unix),
            windows if windows == all => Some(Self::Windows),
            _ => None,
        }
    }

    fn given_to(self, text: &str) -> Cow<'_, str> {
        let unix = text.replace("\r\n", "\n");
        match self {
            Self::Unix => unix.into(),
            Self::Windows => unix.replace('\n', "\r\n").into(),
        }
    }
}

pub(super) fn same_lines(one: &str, other: &str) -> bool {
    one.lines().eq(other.lines())
}

/// What the user is asked before the text is written, and the button that
/// has it written.
struct Question {
    title: String,
    detail: &'static str,
    save: &'static str,
}

/// Who has a file saved.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    /// Who can be asked when something is in the way.
    User,
    /// Vortex, once typing stopped: it says over the text what is in the way.
    Itself,
}

impl Document {
    /// Writes the text to disk; whether nothing is left unsaved. With the
    /// same lines changed there meanwhile, or the file gone, that is up to
    /// the user's answer.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        self.save_by(By::User, window, cx)
    }

    pub(super) fn save_by(
        &mut self,
        by: By,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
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
                OnDisk::AsKnown => this.write(text, by, window, cx),
                // Typed on meanwhile, which the merged text does not have.
                OnDisk::Merged(_) if this.text(cx) != text => this.save_by(by, window, cx),
                OnDisk::Merged(merged) => this.save_merged(&merged, by, window, cx),
                OnDisk::Gone => this.lost_when_saving(Disk::Gone, by, window, cx),
                OnDisk::Unreadable => this.lost_when_saving(Disk::Unreadable, by, window, cx),
                OnDisk::Clashes(disk) => this.clashed_when_saving(disk, by, window, cx),
            });
            match write {
                Ok(write) => write.await,
                Err(_) => false,
            }
        })
    }

    fn save_merged(
        &mut self,
        merged: &str,
        by: By,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        self.replace_text(merged, window, cx);
        let kept = format!(
            "{} had changed on disk. Your changes and those are both kept.",
            self.title()
        );
        window.push_notification(Notification::info(kept), cx);
        self.write(self.text(cx), by, window, cx)
    }

    /// Writes the text where the file was, or is.
    pub(super) fn write_back(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.write(self.text(cx), By::User, window, cx).detach();
    }

    fn write(&self, text: Rope, by: By, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let Some(path) = self.text_path() else {
            return Task::ready(false);
        };
        let (written, anew) = (text.clone(), !path.exists());
        let to = path.clone();
        let write = cx.background_spawn(async move { write_text(&to, &text.to_string()) });
        cx.spawn_in(window, async move |this, cx| {
            let result = write.await;
            let saved = this.update_in(cx, |this, window, cx| match result {
                Ok(()) => {
                    this.saved_as(written, cx);
                    cx.emit(Saved { path, anew });
                    true
                }
                Err(error) => {
                    this.refused(&error.to_string(), by, window, cx);
                    false
                }
            });
            saved.unwrap_or(false)
        })
    }

    /// The file is gone or no text any more: `disk`, which the user may not
    /// know. A save would bring back what an agent deleted or renamed, or
    /// write over what it made.
    fn lost_when_saving(
        &mut self,
        disk: Disk,
        by: By,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let title = self.title();
        let question = if disk == Disk::Gone {
            Question {
                title: format!("{title} is no longer on disk"),
                detail: "It was deleted or renamed since you opened it. Saving creates it again.",
                save: "Save it again",
            }
        } else {
            Question {
                title: format!("{title} is no longer text on disk"),
                detail: "An agent or another program wrote something there that Vortex cannot \
                         read as text. Saving puts your text in its place.",
                save: "Write over it",
            }
        };
        self.set_disk(disk, cx);
        match by {
            By::User => Self::ask_to_write(question, window, cx),
            By::Itself => Task::ready(false),
        }
    }

    fn clashed_when_saving(
        &mut self,
        disk: String,
        by: By,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        self.set_disk(Disk::Changed(disk.clone()), cx);
        match by {
            By::User => self.ask_which(disk, window, cx),
            By::Itself => Task::ready(false),
        }
    }

    fn refused(&mut self, why: &str, by: By, window: &mut Window, cx: &mut Context<Self>) {
        if by == By::User {
            let message = format!("Cannot save {}: {why}", self.title());
            window.push_notification(Notification::error(message), cx);
        }
        self.set_disk(Disk::Refused(why.to_owned()), cx);
    }

    /// Writes the text once the user agrees to.
    fn ask_to_write(question: Question, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let (said, answer) = async_channel::bounded(1);
        let save = Choice::new("restore-file", question.save, move |_, _| {
            let _ = said.try_send(());
        });
        alert::ask(
            question.title,
            question.detail,
            vec![Choice::cancel("cancel-save"), save.main()],
            window,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.recv().await.is_err() {
                return false;
            }
            let write = this.update_in(cx, |this, window, cx| {
                this.write(this.text(cx), By::User, window, cx)
            });
            match write {
                Ok(write) => write.await,
                Err(_) => false,
            }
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
        let take = Choice::new("take-disk", "Use the file on disk", give(Some(false)));
        let keep = Choice::new("keep-mine", "Keep mine", give(Some(true)));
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
                Ok(Some(true)) => this.update_in(cx, |this, window, cx| {
                    this.write(this.text(cx), By::User, window, cx)
                }),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn after(disk: &[u8], text: &str) -> OnDisk {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, disk).unwrap();
        on_disk(&path, "a\nb\nc\n", text)
    }

    #[test]
    fn lines_go_on_ending_as_they_do_on_disk() {
        let merged = |disk: &str, text| match after(disk.as_bytes(), text) {
            OnDisk::Merged(merged) => Some(merged),
            _ => None,
        };
        assert_eq!(
            merged("a\r\nb\r\nc\r\n", "a\nb\nc\nZ").as_deref(),
            Some("a\r\nb\r\nc\r\nZ")
        );
        assert_eq!(
            merged("0\r\na\r\nb\r\nc\r\n", "a\nb\nC\n").as_deref(),
            Some("0\r\na\r\nb\r\nC\r\n"),
            "with lines changed on either side"
        );
        assert!(matches!(after(b"a\nb\nc\n", "x\n"), OnDisk::AsKnown));
        assert!(
            matches!(after(b"a\r\nb\nc\n", "x\n"), OnDisk::AsKnown),
            "a file with both has no way of its own"
        );
    }

    #[test]
    fn what_is_no_text_any_more_is_not_written_over_unasked() {
        assert!(matches!(after(b"\xfeifre\n", "x\n"), OnDisk::Unreadable));
        assert!(matches!(after(b"\0\0", "x\n"), OnDisk::Unreadable));
    }
}
