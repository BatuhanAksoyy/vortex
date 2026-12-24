//! Saving an edited file once typing stops, when `files.auto_save` says so.

use std::time::Duration;

use gpui_kit::{Context, Window};
use vortex_settings::AutoSave;

use super::{document::Document, saving::By};
use crate::config;

impl Document {
    /// Saves the text once it has not changed for the settings' delay; a
    /// further change starts the wait again.
    pub(super) fn save_after_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let files = &config::settings(cx).files;
        let wanted = files.auto_save == AutoSave::AfterDelay && self.is_dirty();
        if !wanted || self.text_path().is_none() {
            self.auto_save = None;
            return;
        }
        let delay = Duration::from_millis(files.auto_save_delay);
        self.auto_save = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let save = this.update_in(cx, |this, window, cx| this.save_by(By::Itself, window, cx));
            if let Ok(save) = save {
                save.await;
            }
        }));
    }
}
