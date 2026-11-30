//! The mouse, for full-screen programs that ask for it, such as `btop` or
//! `htop`. They turn on xterm's mouse modes; while one is on, clicks, drags
//! and the wheel go to the program instead of selecting text.

use std::borrow::Cow;

use alacritty_terminal::{
    event_loop::Msg,
    grid::Dimensions as _,
    term::{Term, TermMode},
};

use crate::{Modifiers, Spot, Terminal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Press(Button),
    Release(Button),
    /// The mouse moved over another cell, with the button held, if any.
    Move(Option<Button>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouse {
    pub action: MouseAction,
    pub spot: Spot,
    pub modifiers: Modifiers,
}

impl Terminal {
    /// Whether the program takes the mouse now. Shift held leaves the mouse
    /// to selecting, as other terminals do.
    #[must_use]
    pub fn wants_mouse(&self, shift: bool) -> bool {
        !shift && self.term.lock().mode().intersects(TermMode::MOUSE_MODE)
    }

    /// Tells the program about `mouse`, if its mode asks for it.
    pub fn mouse(&self, mouse: Mouse) {
        let bytes = report(&self.term.lock(), mouse);
        if let Some(bytes) = bytes {
            let _ = self.pty.send(Msg::Input(Cow::Owned(bytes)));
        }
    }
}

pub(crate) fn report<T>(term: &Term<T>, mouse: Mouse) -> Option<Vec<u8>> {
    let mode = *term.mode();
    let wanted = match mouse.action {
        MouseAction::Press(_) | MouseAction::Release(_) => mode.intersects(TermMode::MOUSE_MODE),
        MouseAction::Move(Some(_)) => {
            mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION)
        }
        MouseAction::Move(None) => mode.contains(TermMode::MOUSE_MOTION),
    };
    if !wanted {
        return None;
    }
    let column = mouse.spot.column.min(term.columns().saturating_sub(1)) + 1;
    let line = mouse.spot.line.min(term.screen_lines().saturating_sub(1)) + 1;
    let sgr = mode.contains(TermMode::SGR_MOUSE);
    let code = code(mouse, sgr)?;
    if sgr {
        let end = if matches!(mouse.action, MouseAction::Release(_)) {
            'm'
        } else {
            'M'
        };
        return Some(format!("\x1b[<{code};{column};{line}{end}").into_bytes());
    }
    let mut bytes = b"\x1b[M".to_vec();
    let utf8 = mode.contains(TermMode::UTF8_MOUSE);
    for value in [code, column, line] {
        push_value(&mut bytes, value + 32, utf8)?;
    }
    Some(bytes)
}

/// xterm's button code, with the held modifiers and motion added.
fn code(mouse: Mouse, sgr: bool) -> Option<usize> {
    let button = |button: Button| match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
        Button::WheelUp => 64,
        Button::WheelDown => 65,
    };
    let base = match mouse.action {
        MouseAction::Press(pressed) => button(pressed),
        // Wheels are never released.
        MouseAction::Release(Button::WheelUp | Button::WheelDown) => return None,
        // Only SGR says which button was let go.
        MouseAction::Release(released) if sgr => button(released),
        MouseAction::Release(_) => 3,
        MouseAction::Move(held) => 32 + held.map_or(3, button),
    };
    let held = mouse.modifiers;
    let modifiers =
        4 * usize::from(held.shift) + 8 * usize::from(held.alt) + 16 * usize::from(held.control);
    Some(base + modifiers)
}

/// One value of the old encoding: a byte, or with UTF-8 mouse on, a
/// character, for wider screens. `None` when it does not fit.
fn push_value(bytes: &mut Vec<u8>, value: usize, utf8: bool) -> Option<()> {
    if !utf8 {
        bytes.push(u8::try_from(value).ok()?);
        return Some(());
    }
    let value = u32::try_from(value).ok().filter(|value| *value < 2048)?;
    let mut buffer = [0; 4];
    bytes.extend_from_slice(char::from_u32(value)?.encode_utf8(&mut buffer).as_bytes());
    Some(())
}
