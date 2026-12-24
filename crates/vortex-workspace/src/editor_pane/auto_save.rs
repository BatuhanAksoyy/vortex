//! Saving an edited file once typing stops, when `files.auto_save` says so.

use std::time::Duration;

use gpui_kit::{AppContext as _, Context, component::input::Rope};
use vortex_settings::AutoSave;

use super::{Saved, document::Document, reading::write_text, saving};
use crate::config;

impl Document {
    /// Saves the text once it has not changed for the settings' delay; a
    /// further change starts the wait again.
    pub(super) fn save_after_typing(&mut self, cx: &mut Context<Self>) {
        let files = &config::settings(cx).files;
        let (Some(path), true) = (self.text_path(), files.auto_save == AutoSave::AfterDelay) else {
            self.auto_save = None;
            return;
        };
        if !self.is_dirty() {
            self.auto_save = None;
            return;
        }
        let delay = Duration::from_millis(files.auto_save_delay);
        self.auto_save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let texts = this.update(cx, |this, cx| (this.text(cx), this.known().clone()));
            let Ok((text, known)) = texts else {
                return;
            };
            let written = text.clone();
            let file = path.clone();
            let write = cx.background_spawn(async move {
                // Bringing two changes together is for a save the user sees.
                let safe = saving::unchanged(&file, &known.to_string());
                safe.then(|| write_text(&file, &text.to_string()))
                    .transpose()
            });
            match write.await {
                Ok(None) => {}
                Ok(Some(())) => drop(this.update(cx, |this, cx| this.auto_saved(written, cx))),
                Err(error) => log::warn!("cannot save {}: {error}", path.display()),
            }
        }));
    }

    fn auto_saved(&mut self, text: Rope, cx: &mut Context<Self>) {
        self.saved_as(text, cx);
        cx.emit(Saved);
    }
}
