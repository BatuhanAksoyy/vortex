//! What tells, on the first start of a newer Vortex, that it changed: a
//! notice at the window's lower right, which offers the notes of what changed
//! since the one that ran before in a dialog.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, SharedString, TestSupportExt as _, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
        notification::Notification,
        text::TextView,
    },
    div, px,
};

/// Wide enough for a changelog line to read as one.
const WIDTH: f32 = 560.;

/// Tells the window that Vortex was updated, with a button for `notes`, the
/// changelog's Markdown. The notice stays until it is closed or used, so an
/// update is not missed while the person is elsewhere; no dialog takes the
/// window over.
pub fn announce(notes: String, window: &mut Window, cx: &mut App) {
    let title = format!("Vortex updated to {}", vortex_update::CURRENT);
    let note = Notification::success(title)
        .id::<Announced>()
        .placement(Anchor::BottomRight)
        .action(move |_, _, _| {
            let notes = notes.clone();
            Button::new("whats-new-open")
                .label("View Release Notes")
                .on_click(move |_, window, cx| {
                    window.remove_notification::<Announced>(cx);
                    show(notes.clone(), window, cx);
                })
        });
    window.push_notification(note, cx);
}

/// Names the notice, so that it can be taken away once its button is used.
struct Announced;

/// Shows `notes`, the changelog's Markdown, over the window.
pub fn show(notes: String, window: &mut Window, cx: &mut App) {
    let title = SharedString::from(format!("What's New in Vortex {}", vortex_update::CURRENT));
    let notes = SharedString::from(notes);
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(title.clone())
            .w(px(WIDTH))
            .child(
                div()
                    .id("whats-new")
                    .test_support()
                    .aria_label(notes.clone())
                    .child(TextView::markdown("whats-new-notes", notes.clone()).selectable(true)),
            )
            .footer(
                DialogFooter::new().child(
                    Button::new("whats-new-close")
                        .primary()
                        .label("Close")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
}
