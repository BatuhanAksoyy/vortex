//! Tab while going through the window with it. In the text it indents, so
//! one more press on the way through would change the file: reached by Tab,
//! the editor lets the next one go on, until Enter starts the editing.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Keystroke, KeystrokeEvent, Subscription, TestSupportExt, Window,
    component::ActiveTheme as _, div,
};

use super::EditorPane;
use crate::{commands::ToggleTabMovesFocus, keys};

#[derive(Default)]
pub(super) struct Tabbing {
    /// Tab goes on to what comes after the editor.
    moves_on: bool,
    /// Tab was pressed elsewhere and may arrive here.
    arriving: bool,
    _keys: Vec<Subscription>,
}

impl Tabbing {
    pub(super) fn follow(cx: &mut Context<EditorPane>) -> Self {
        let pane = cx.entity().downgrade();
        let before = cx.intercept_keystrokes(move |event, window, cx| {
            let _ = pane.update(cx, |pane, cx| pane.before_key(event, window, cx));
        });
        let after = cx.observe_keystrokes(|pane, event, window, cx| {
            if let (Some(action), Some(document)) = (&event.action, pane.active_document())
                && pane.has_keyboard(window, cx)
            {
                document.update(cx, |document, _| document.ran(action.as_ref()));
            }
            if std::mem::take(&mut pane.tabbing.arriving) && pane.has_keyboard(window, cx) {
                pane.tabbing.moves_on = true;
                cx.notify();
            }
        });
        Self {
            _keys: vec![before, after],
            ..Self::default()
        }
    }
}

/// What a key press is to an editor that Tab passes through.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Tab,
    BackTab,
    Enter,
    /// It edits nothing here, so the way through goes on.
    Shortcut,
    Text,
}

impl Press {
    fn of(keystroke: &Keystroke) -> Self {
        let modifiers = keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || keystroke.is_modifier_key() {
            return Self::Shortcut;
        }
        match (keystroke.key.as_str(), modifiers.shift) {
            ("tab", false) => Self::Tab,
            ("tab", true) => Self::BackTab,
            ("enter", _) => Self::Enter,
            _ => Self::Text,
        }
    }
}

impl EditorPane {
    /// Gives the file shown the keyboard.
    pub fn focus_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(document) = self.active_document() {
            document.update(cx, |document, cx| document.focus(window, cx));
        }
    }

    fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.active_document()
            .is_some_and(|document| document.read(cx).is_focused(window, cx))
    }

    fn before_key(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = Press::of(&event.keystroke);
        if !self.has_keyboard(window, cx) {
            self.tabbing.arriving = matches!(key, Press::Tab | Press::BackTab);
            self.tabbing.moves_on = false;
            return;
        }
        if !self.tabbing.moves_on || key == Press::Shortcut {
            return;
        }
        match key {
            Press::Tab => window.focus_next(cx),
            Press::BackTab => window.focus_prev(cx),
            _ => {}
        }
        if key != Press::Text {
            cx.stop_propagation();
        }
        self.tabbing.moves_on = false;
        cx.notify();
    }

    /// Has Tab leave the editor rather than indent, or indent again.
    pub fn toggle_tab_moves_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(document) = self.active_document() {
            document.update(cx, |document, cx| document.focus(window, cx));
            self.tabbing.moves_on ^= true;
            cx.notify();
        }
    }

    /// Says what Tab does while it moves on.
    pub(super) fn render_tab_hint(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let theme = cx.theme();
        let shown = self.tabbing.moves_on && self.has_keyboard(window, cx);
        shown.then(|| {
            let key = window
                .highest_precedence_binding_for_action(&ToggleTabMovesFocus)
                .map(|binding| keys::worded(&keys::written(&binding)));
            let switch = key.map_or_else(String::new, |key| format!(". {key} switches"));
            div()
                .id("editor-tab-hint")
                .test_support()
                .absolute()
                .bottom_2()
                .right_4()
                .px_2()
                .py_1()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(format!("Tab moves on, Enter edits{switch}"))
        })
    }
}
