//! Taking the keys a command is to have as they are pressed, and asking
//! before another command loses its own to them.

use std::time::Duration;

use gpui_kit::{Context, Keystroke, Subscription, Task};

use super::ShortcutsPage;
use crate::keys::{self, Clash};

/// How long a second press may take after the first.
const SECOND_PRESS: Duration = Duration::from_millis(1200);

/// The command whose keys are being pressed.
pub(super) struct Recording {
    pub(super) command: &'static str,
    /// The first press, as `keybindings.json` writes it.
    pub(super) first: Option<String>,
    /// Takes the keys before any binding can act on them.
    _taking: Subscription,
    /// Ends the recording when no second press comes.
    _waiting: Option<Task<()>>,
}

/// Keys pressed for `command` that others use, until the user says.
pub(super) struct Asked {
    pub(super) command: &'static str,
    pub(super) keys: String,
    pub(super) clashes: Vec<Clash>,
}

impl ShortcutsPage {
    /// Waits for the keys of `command`; Escape gives up.
    pub(super) fn record(&mut self, command: &'static str, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        let taking = cx.intercept_keystrokes(move |event, _, cx| {
            let keystroke = event.keystroke.clone();
            if keystroke.is_modifier_key() {
                return;
            }
            cx.stop_propagation();
            let _ = page.update(cx, |page, cx| page.pressed(&keystroke, cx));
        });
        self.recording = Some(Recording {
            command,
            first: None,
            _taking: taking,
            _waiting: None,
        });
        self.asked = None;
        self.error = None;
        cx.notify();
    }

    fn pressed(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        cx.notify();
        let Some(mut recording) = self.recording.take() else {
            return;
        };
        self.error = None;
        let plain = !keystroke.modifiers.modified();
        let pressed = keys::file_text(keystroke);
        match (recording.first.take(), keystroke.key.as_str()) {
            (_, "escape") if plain => {}
            (Some(first), "enter") if plain => self.recorded(recording.command, first, cx),
            (Some(first), _) => {
                self.recorded(recording.command, format!("{first} {pressed}"), cx);
            }
            (None, _) if keys::types(keystroke) => {
                self.error = Some(alone(&pressed).into());
                self.recording = Some(recording);
            }
            (None, _) => {
                let waiting = cx.spawn(async move |page, cx| {
                    cx.background_executor().timer(SECOND_PRESS).await;
                    let _ = page.update(cx, Self::no_second_press);
                });
                self.recording = Some(Recording {
                    first: Some(pressed),
                    _waiting: Some(waiting),
                    ..recording
                });
            }
        }
    }

    fn no_second_press(&mut self, cx: &mut Context<Self>) {
        if let Some(recording) = self.recording.take()
            && let Some(first) = recording.first
        {
            self.recorded(recording.command, first, cx);
        }
    }

    /// Writes `keys` for `command`, unless another command uses them.
    fn recorded(&mut self, command: &'static str, keys: String, cx: &mut Context<Self>) {
        cx.notify();
        let clashes = match vortex_keymap::to_gpui_keystrokes(&keys) {
            Ok(keys) => keys::clashes(command, &keys, &self.keymap, cx),
            Err(error) => {
                self.error = Some(format!("Not saved: {error}").into());
                return;
            }
        };
        let asked = Asked {
            command,
            keys,
            clashes,
        };
        if asked.clashes.is_empty() {
            self.give(&asked, cx);
        } else {
            self.asked = Some(asked);
        }
    }

    /// Gives the keys asked about to their command, and takes them from the
    /// others.
    pub(super) fn replace(&mut self, cx: &mut Context<Self>) {
        if let Some(asked) = self.asked.take() {
            self.give(&asked, cx);
        }
    }

    fn give(&mut self, asked: &Asked, cx: &mut Context<Self>) {
        self.write(
            |user| {
                vortex_keymap::rebind(&taken_from(user, asked)?, asked.command, Some(&asked.keys))
            },
            cx,
        );
    }
}

/// Why `keys` cannot be a command's by themselves.
pub(crate) fn alone(keys: &str) -> String {
    let held = if cfg!(target_os = "macos") {
        "Control, Option or Command"
    } else {
        "Ctrl or Alt"
    };
    let keys = keys::worded(&keys.replace('+', "-"));
    format!("{keys} alone is for typing. Press it with {held}.")
}

/// The user's file with the keys asked about taken from their commands.
fn taken_from(user: &str, asked: &Asked) -> anyhow::Result<String> {
    asked
        .clashes
        .iter()
        .try_fold(user.to_owned(), |user, clash| {
            vortex_keymap::unbind(&user, clash.id, &clash.keys)
        })
}
