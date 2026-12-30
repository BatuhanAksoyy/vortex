//! Text that takes more than a key each: dead keys, as `~` is on a German
//! Mac, `AltGr` on Windows, and the input methods of Chinese or Japanese. The
//! system hands it over whole; until then the screen shows how far it is.

use std::ops::Range;

use gpui_kit::{
    App, Bounds, Context, ElementInputHandler, Entity, EntityInputHandler, KeyDownEvent, Pixels,
    Point, UTF16Selection, Window,
};

use super::TerminalPanel;

/// Takes text for `panel`, drawn in `bounds`, while it has the keyboard.
pub(super) fn listen(
    panel: &Entity<TerminalPanel>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let focus = panel.read(cx).focus.clone();
    window.handle_input(&focus, ElementInputHandler::new(bounds, panel.clone()), cx);
}

/// Whether the text of a key comes from the system after the key itself.
///
/// Windows tells `AltGr` as Ctrl and Alt, which would make a shortcut of `@`,
/// and says so. It also finishes a dead key only in the text it sends, which
/// it leaves out for keys that were taken; so there the text of every key is
/// waited for.
pub(super) fn follows(event: &KeyDownEvent, on_windows: bool) -> bool {
    let held = event.keystroke.modifiers;
    let types = event.keystroke.key_char.is_some();
    let plain = !held.control && !held.alt && !held.platform;
    types && (event.prefer_character_input || (on_windows && plain))
}

impl TerminalPanel {
    /// Types `text`, which ends what was being composed.
    pub(super) fn type_text(&mut self, text: Vec<u8>, cx: &mut Context<Self>) {
        self.compose("", cx);
        if let Some(terminal) = self.terminal()
            && !text.is_empty()
        {
            terminal.write(text);
        }
    }

    fn compose(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.composing != text {
            self.composing = text.to_owned().into();
            cx.notify();
        }
    }
}

/// The shell keeps its text to itself; input methods only hand text over.
impl EntityInputHandler for TerminalPanel {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let length = self.composing.encode_utf16().count();
        (length > 0).then_some(0..length)
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.compose("", cx);
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.type_text(text.as_bytes().to_vec(), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.compose(text, cx);
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(self.grid.cursor_bounds())
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Keystroke, Modifiers, TestAppContext};

    use super::*;

    fn pressed(modifiers: Modifiers, text: Option<&str>, prefer: bool) -> KeyDownEvent {
        KeyDownEvent {
            keystroke: Keystroke {
                modifiers,
                key: "q".into(),
                key_char: text.map(str::to_owned),
            },
            is_held: false,
            prefer_character_input: prefer,
        }
    }

    #[test]
    fn altgr_on_windows_types_and_ctrl_alt_does_not() {
        let held = Modifiers {
            control: true,
            alt: true,
            ..Modifiers::default()
        };
        assert!(follows(&pressed(held, Some("@"), true), true));
        assert!(!follows(&pressed(held, None, false), true));
        assert!(!follows(&pressed(Modifiers::alt(), Some("q"), false), true));
    }

    #[test]
    fn plain_text_is_waited_for_where_a_dead_key_needs_it() {
        let plain = pressed(Modifiers::default(), Some("q"), false);
        assert!(follows(&plain, true));
        assert!(!follows(&plain, false));
        assert!(!follows(&pressed(Modifiers::default(), None, false), true));
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn what_is_composed_is_shown_and_typed_once_it_is_whole(cx: &mut TestAppContext) {
        use gpui_kit::AppContext as _;

        use crate::terminal::{Home, State};

        let folder = tempfile::tempdir().unwrap();
        cx.update(gpui_kit::init);
        let (window, panel) = cx
            .update(|cx| {
                gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                    cx.new(|cx| TerminalPanel::new(Home::default(), 1, None, window, cx))
                })
            })
            .unwrap();
        let size = vortex_terminal::Size {
            columns: 80,
            lines: 24,
            cell_width: 8,
            cell_height: 16,
        };
        let start = vortex_terminal::Start::default();
        let (terminal, _events) =
            vortex_terminal::Terminal::spawn(folder.path(), size, start).unwrap();
        let act =
            |cx: &mut TestAppContext,
             act: fn(&mut TerminalPanel, &mut Window, &mut Context<TerminalPanel>)| {
                cx.update_window(window, |_, window, cx| {
                    panel.update(cx, |panel, cx| act(panel, window, cx));
                })
                .unwrap();
            };
        panel.update(cx, |panel, _| panel.state = State::Running(terminal));
        act(cx, |panel, window, cx| {
            panel.replace_and_mark_text_in_range(None, "に", None, window, cx);
            assert_eq!(panel.marked_text_range(window, cx), Some(0..1));
        });
        act(cx, |panel, window, cx| {
            panel.replace_and_mark_text_in_range(None, "にほん", None, window, cx);
            panel.replace_text_in_range(None, "日本", window, cx);
            assert_eq!(panel.marked_text_range(window, cx), None);
        });
        let seen = || {
            cx.read_entity(&panel, |panel, _| {
                panel
                    .terminal()
                    .is_some_and(|it| it.text(24).contains("日本"))
            })
        };
        let begun = std::time::Instant::now();
        while !seen() {
            assert!(begun.elapsed().as_secs() < 20, "it reaches the shell");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
