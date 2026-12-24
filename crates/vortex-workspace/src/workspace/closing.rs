//! Asks before a session whose turn still runs is ended with its tab, its
//! window or Vortex: the agent stops there, and the messages waiting for the
//! turn are lost.

use gpui_kit::{
    App, Context, Entity, Window,
    component::{TitleBar, WindowExt as _, button::ButtonVariant},
};

use super::Workspace;
use crate::{chat_panel::ChatPanel, remote};

impl Workspace {
    pub(super) fn ask_to_close_chat(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !panel.read(cx).is_working(cx) {
            self.close_chat(panel, window, cx);
            return;
        }
        let (workspace, closed) = (cx.entity().downgrade(), panel.clone());
        ask(
            Asked {
                title: "Close this session?",
                verb: "Close",
                count: 1,
            },
            window,
            cx,
            move |window, cx| {
                let _ = workspace.update(cx, |this, cx| this.close_chat(&closed, window, cx));
            },
        );
    }
}

pub(crate) fn ask_to_quit(window: &mut Window, cx: &mut App) {
    let asked = Asked {
        title: "Quit Vortex?",
        verb: "Quit",
        count: remote::hub(cx).read(cx).working(None, cx),
    };
    ask(asked, window, cx, |_, cx| cx.quit());
}

/// The bar whose buttons, where the system draws none, close the window
/// without asking it first.
pub(super) fn title_bar() -> TitleBar {
    TitleBar::new().on_close_window(|_, window, cx| {
        if may_close(window, cx) {
            window.remove_window();
        }
    })
}

/// Whether `window` may close now; if not, the user is asked, and closing it
/// is up to the answer.
pub(super) fn may_close(window: &mut Window, cx: &mut App) -> bool {
    let this = Some(window.window_handle());
    let count = remote::hub(cx).read(cx).working(this, cx);
    if count > 0 {
        let asked = Asked {
            title: "Close this window?",
            verb: "Close",
            count,
        };
        ask(asked, window, cx, |window, _| window.remove_window());
    }
    count == 0
}

/// What is asked before `count` sessions at work are stopped by `verb`.
#[derive(Clone, Copy)]
struct Asked {
    title: &'static str,
    verb: &'static str,
    count: usize,
}

/// Asks `asked`, in place of what else is asked in `window`, and does `end`
/// once agreed to.
fn ask(
    asked: Asked,
    window: &mut Window,
    cx: &mut App,
    end: impl Fn(&mut Window, &mut App) + Clone + 'static,
) {
    let Asked { title, verb, count } = asked;
    let description = if count == 1 {
        "An agent is still working. This stops it, and messages waiting to be sent are lost."
            .to_owned()
    } else {
        format!(
            "{count} agents are still working. This stops them, and messages waiting to be \
             sent are lost."
        )
    };
    window.close_all_dialogs(cx);
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let end = end.clone();
        dialog
            .confirm()
            .title(title)
            .description(description.clone())
            .ok_text(verb)
            .ok_variant(ButtonVariant::Danger)
            .on_ok(move |_, window, cx| {
                end(window, cx);
                true
            })
    });
}
