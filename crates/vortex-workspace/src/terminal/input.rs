//! The keyboard and the mouse over the screen. Vortex's own shortcuts come
//! first; the rest is the shell's.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, CursorStyle, KeyBinding, KeyDownEvent, Keystroke,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, NoAction, Pixels, Point,
    ScrollEvent, Window, div,
};
use vortex_terminal::{Button, Key, Modifiers, Mouse, MouseAction};

use super::{KEY_CONTEXT, TerminalPanel};

/// Leaves to the shell the keys that elsewhere move the focus.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(
        ["tab", "shift-tab"].map(|key| KeyBinding::new(key, NoAction {}, Some(KEY_CONTEXT))),
    );
}

enum Clipboard {
    Copy,
    Paste,
}

impl TerminalPanel {
    pub(super) fn screen_area(
        &self,
        content: AnyElement,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .id("terminal-screen")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_any_mouse_down(cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(content)
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        match clipboard(stroke, cx) {
            Some(Clipboard::Copy) => return self.copy(cx),
            Some(Clipboard::Paste) => return self.paste(cx),
            None => {}
        }
        // Left to the menus and to the application, as Cmd+Q is.
        if stroke.modifiers.platform {
            return;
        }
        let Some(terminal) = self.terminal() else {
            return;
        };
        let held = stroke.modifiers;
        let key = Key {
            name: &stroke.key,
            text: stroke.key_char.as_deref(),
            modifiers: Modifiers {
                shift: held.shift,
                alt: held.alt,
                control: held.control,
            },
        };
        if let Some(bytes) = terminal.key(&key) {
            terminal.write(bytes);
            cx.stop_propagation();
        }
    }

    fn copy(&self, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if let Some(text) = self
            .terminal()
            .and_then(vortex_terminal::Terminal::selection)
        {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste(&self, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        if let (Some(terminal), Some(text)) = (self.terminal(), text) {
            terminal.paste(&text);
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        if let Some(button) = button(event.button) {
            let action = MouseAction::Press(button);
            if self.tell_program(action, event.position, event.modifiers) {
                return;
            }
        }
        if event.button != MouseButton::Left {
            return;
        }
        let spot = self.grid.spot(event.position);
        if let Some(terminal) = self.terminal() {
            terminal.select_from(spot, event.click_count >= 2);
            self.selecting = true;
            cx.notify();
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let held = event.pressed_button.and_then(button);
        let spot = self.grid.spot(event.position);
        let cell = (spot.line, spot.column);
        if !self.selecting && self.pointed != Some(cell) {
            let action = MouseAction::Move(held);
            if self.tell_program(action, event.position, event.modifiers) {
                self.pointed = Some(cell);
                return;
            }
        }
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        if let Some(terminal) = self.terminal() {
            terminal.select_to(self.grid.spot(event.position));
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if self.selecting {
            self.selecting = false;
            return;
        }
        if let Some(button) = button(event.button) {
            self.tell_program(
                MouseAction::Release(button),
                event.position,
                event.modifiers,
            );
        }
    }

    /// Tells the program in the shell about the mouse, if it asked for it;
    /// whether it was told.
    fn tell_program(
        &self,
        action: MouseAction,
        position: Point<Pixels>,
        held: gpui_kit::Modifiers,
    ) -> bool {
        let Some(terminal) = self.terminal() else {
            return false;
        };
        if !terminal.wants_mouse(held.shift) {
            return false;
        }
        terminal.mouse(Mouse {
            action,
            spot: self.grid.spot(position),
            modifiers: Modifiers {
                shift: held.shift,
                alt: held.alt,
                control: held.control,
            },
        });
        true
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let height = f32::from(self.grid.line_height());
        self.scrolled += f32::from(event.delta.pixel_delta(self.grid.line_height()).y);
        let lines = (self.scrolled / height).trunc();
        if lines == 0. {
            return;
        }
        self.scrolled -= lines * height;
        // Wheels move a few lines at a time, far from the limits.
        let whole = i32::try_from(usize::from(gpui_kit::px(lines.abs()))).unwrap_or(0);
        let wheel = if lines > 0. {
            Button::WheelUp
        } else {
            Button::WheelDown
        };
        let action = MouseAction::Press(wheel);
        if self.tell_program(action, event.position, event.modifiers) {
            for _ in 1..whole {
                self.tell_program(action, event.position, event.modifiers);
            }
            return;
        }
        if let Some(terminal) = self.terminal() {
            terminal.scroll(if lines > 0. { whole } else { -whole });
            cx.notify();
        }
    }
}

/// The buttons programs hear of; the back and forward ones are not.
fn button(button: MouseButton) -> Option<Button> {
    match button {
        MouseButton::Left => Some(Button::Left),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Right => Some(Button::Right),
        MouseButton::Navigate(_) => None,
    }
}

/// Copy and paste: Cmd+C and Cmd+V on macOS, Ctrl+Shift+C and Ctrl+Shift+V
/// elsewhere, where Ctrl+C belongs to the shell.
fn clipboard(stroke: &Keystroke, cx: &App) -> Option<Clipboard> {
    let held = stroke.modifiers;
    let chord = if cx.platform_info().is_mac() {
        held.platform && !held.control && !held.alt
    } else {
        held.control && held.shift && !held.alt
    };
    match stroke.key.as_str() {
        "c" if chord => Some(Clipboard::Copy),
        "v" if chord => Some(Clipboard::Paste),
        _ => None,
    }
}
