//! What becomes of an open file on disk, where agents and other programs
//! change, delete and rename files too. A line over the text tells what the
//! user has to know before they write on, until it is settled.

use std::{io, path::Path};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, SharedString, TestSupportExt, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        diff::DiffState,
        h_flex,
        input::Rope,
    },
    div,
};
use vortex_settings::AutoSave;

use super::{
    AskClose,
    document::{Document, View, same},
    picture::PictureView,
    reading::read_text,
    saving::same_lines,
};
use crate::config;

/// How the file stands to the text it was read as.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) enum Disk {
    #[default]
    AsKnown,
    /// It holds this now, while the user had changes of their own.
    Changed(String),
    Gone,
    /// It holds something now that Vortex cannot read as text.
    Unreadable,
    /// It could not be written, for this reason.
    Refused(String),
}

/// What the file holds now, or how it stands when that is no text.
fn look(path: &Path) -> Result<String, Disk> {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(Disk::Gone),
        _ => read_text(path).map_err(|_| Disk::Unreadable),
    }
}

type Act = fn(&mut Document, &ClickEvent, &mut Window, &mut Context<Document>);

/// A button's id, its label and what it does.
type Remedy = (&'static str, &'static str, Act);

impl Document {
    /// Reads the file and the last commit again: agents and other programs
    /// change both. Unsaved changes are kept.
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_base(cx);
        if let Some(picture) = &self.picture {
            picture.update(cx, PictureView::refresh);
        }
        let Some(path) = self.text_path() else {
            return;
        };
        let read = cx.background_spawn(async move { look(&path) });
        self.reload = Some(cx.spawn_in(window, async move |this, cx| {
            let found = read.await;
            let _ = this.update_in(cx, |this, window, cx| match found {
                Ok(text) => this.follow(text, window, cx),
                Err(disk) => this.set_disk(disk, cx),
            });
        }));
    }

    /// The file holds `disk` now.
    fn follow(&mut self, disk: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_dirty() {
            self.set_disk(Disk::AsKnown, cx);
            if !same(&Rope::from(disk.as_str()), self.known()) {
                self.replace_text(&disk, window, cx);
                self.saved_as(self.text(cx), cx);
                self.text_changed(window, cx);
            }
            return;
        }
        if !same_lines(&disk, &self.known().to_string()) {
            self.set_disk(Disk::Changed(disk), cx);
        } else if !matches!(self.disk, Disk::Refused(_)) {
            self.set_disk(Disk::AsKnown, cx);
        }
    }

    pub(super) fn set_disk(&mut self, disk: Disk, cx: &mut Context<Self>) {
        if self.disk == disk {
            return;
        }
        if matches!(self.view, View::Clash(_)) {
            self.view = View::Text;
        }
        self.disk = disk;
        cx.notify();
    }

    pub fn is_gone(&self) -> bool {
        self.disk == Disk::Gone
    }

    /// Switches between the text and how it differs from the file on disk.
    pub(super) fn toggle_clash(&mut self, cx: &mut Context<Self>) {
        self.view = match (&self.view, &self.disk) {
            (View::Clash(_), _) => View::Text,
            (_, Disk::Changed(disk)) => {
                let files = self.diff_files(disk, &self.text(cx).to_string());
                View::Clash(cx.new(|cx| DiffState::new(files, cx)))
            }
            _ => return,
        };
        cx.notify();
    }

    /// What the user has to know of the file, and what can be done about it.
    fn told_of_disk(&self, cx: &App) -> Option<(String, Vec<Remedy>)> {
        let title = self.title();
        let save: Act = |this, _, window, cx| this.save(window, cx).detach();
        Some(match &self.disk {
            Disk::AsKnown => return None,
            Disk::Changed(_) => {
                let waits = match config::settings(cx).files.auto_save {
                    AutoSave::AfterDelay => " It is not saved by itself until you save it once.",
                    AutoSave::Off => "",
                };
                let compare = if matches!(self.view, View::Clash(_)) {
                    "Show my text"
                } else {
                    "Show changes"
                };
                let toggle: Act = |this, _, _, cx| this.toggle_clash(cx);
                (
                    format!("{title} changed on disk while you were editing it.{waits}"),
                    vec![
                        ("disk-compare", compare, toggle),
                        ("disk-merge", "Save and merge", save),
                    ],
                )
            }
            Disk::Gone => (
                format!("{title} is no longer on disk."),
                vec![
                    ("disk-restore", "Restore", |this, _, window, cx| {
                        this.write_back(window, cx);
                    }),
                    ("disk-close", "Close", |_, _, _, cx| cx.emit(AskClose)),
                ],
            ),
            Disk::Unreadable => (
                format!("{title} changed on disk to something Vortex cannot read as text."),
                vec![
                    ("disk-over", "Save my text", save),
                    ("disk-close", "Close", |_, _, _, cx| cx.emit(AskClose)),
                ],
            ),
            Disk::Refused(why) => (
                format!("{title} could not be saved: {why}"),
                vec![("disk-again", "Try again", save)],
            ),
        })
    }

    /// Says what the user has to know of the file, over its text.
    pub(super) fn render_disk(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (said, remedies) = self.told_of_disk(cx)?;
        let buttons = remedies.into_iter().map(|(id, label, act)| {
            Button::new(id)
                .ghost()
                .xsmall()
                .label(label)
                .on_click(cx.listener(act))
        });
        let theme = cx.theme();
        let said = SharedString::from(said);
        Some(
            h_flex()
                .id("editor-disk")
                .test_support()
                .aria_label(said.clone())
                .flex_none()
                .flex_wrap()
                .gap_2()
                .px_3()
                .py_1()
                .text_xs()
                .border_b_1()
                .border_color(theme.warning)
                .bg(theme.warning.opacity(0.1))
                .child(div().flex_1().min_w_40().child(said))
                .children(buttons),
        )
    }
}
