//! Sessions among the windows: which one shows a session, and moving one
//! to another.

use gpui_kit::{AnyWindowHandle, App, Entity};

use vortex_bridge::Start;

use super::{OpenWindows, Opening, Windows, open, workspaces};
use crate::{
    chat_panel::ChatPanel,
    kept_windows::KeptWindows,
    saved_layout::{LayoutFile, Pane, SavedChat},
};

/// Opens another window on the session `saved` alone.
pub(crate) fn open_with_session(saved: SavedChat, cx: &mut App) {
    let shared = cx.try_global::<Windows>();
    let Some(layouts) =
        shared.and_then(|shared| Some(shared.data_dir.as_ref()?.join("layouts.json")))
    else {
        return;
    };
    let key = KeptWindows::beside(&layouts).unused_key();
    // As at a start: the window opens on the layout kept for it.
    let pane = Pane::Tabs {
        active: 0,
        chats: vec![saved],
    };
    if let Err(error) = LayoutFile::new(layouts).for_window(&key).save(Some(pane)) {
        log::warn!("cannot hand the session to its window: {error:#}");
    }
    let opening = Opening {
        start: Start::default(),
        key,
        place: None,
        notes: None,
    };
    open(opening, cx);
}

/// Opens the session `saved` in `window`, which comes to the front.
pub(crate) fn give_session(window: AnyWindowHandle, saved: &SavedChat, cx: &mut App) {
    let workspace = workspaces(Some(window), cx).next();
    let _ = window.update(cx, |_, window, cx| {
        window.activate_window();
        if let Some(workspace) = workspace {
            workspace.update(cx, |workspace, cx| {
                workspace.receive_session(saved, None, window, cx);
            });
        }
    });
}

/// The windows other than `this`, each by its name.
pub(crate) fn others(this: AnyWindowHandle, cx: &App) -> Vec<(AnyWindowHandle, String)> {
    let open = cx.try_global::<OpenWindows>().into_iter();
    open.flat_map(|open| &open.0)
        .filter(|(window, _)| *window != this)
        .filter_map(|(window, workspace)| {
            let workspace = workspace.upgrade()?;
            Some((*window, workspace.read(cx).name(cx)))
        })
        .collect()
}

/// The window other than `this` that shows the conversation `session`.
pub(crate) fn showing_elsewhere(
    session: &str,
    this: AnyWindowHandle,
    cx: &App,
) -> Option<AnyWindowHandle> {
    let open = &cx.try_global::<OpenWindows>()?.0;
    let mut others = open.iter().filter(|(window, _)| *window != this);
    others
        .find(|(_, workspace)| {
            let workspace = workspace.upgrade();
            workspace.is_some_and(|it| it.read(cx).chat_showing(session, cx).is_some())
        })
        .map(|(window, _)| *window)
}

/// Whether a tab of any window shows the conversation `session`.
pub(crate) fn is_shown(session: &str, cx: &App) -> bool {
    workspaces(None, cx).any(|it| it.read(cx).chat_showing(session, cx).is_some())
}

/// Shows `panel`, a chat of `window`, which has come to the front.
pub(crate) fn show_chat(panel: &Entity<ChatPanel>, window: AnyWindowHandle, cx: &mut App) {
    let panel = panel.clone();
    // Deferred: the window asking is still being updated.
    cx.defer(move |cx| {
        let Some(workspace) = workspaces(Some(window), cx).next() else {
            return;
        };
        let _ = window.update(cx, |_, window, cx| {
            if workspace.read(cx).holds(&panel) {
                workspace.update(cx, |it, cx| it.show_chat_panel(&panel, window, cx));
            }
        });
    });
}

/// Brings `window` to the front, on its tab with the conversation `session`.
pub(crate) fn show_conversation(window: AnyWindowHandle, session: String, cx: &mut App) {
    // Deferred: the window asking is still being updated.
    cx.defer(move |cx| {
        let Some(workspace) = workspaces(Some(window), cx).next() else {
            return;
        };
        let _ = window.update(cx, |_, window, cx| {
            window.activate_window();
            if let Some(panel) = workspace.read(cx).chat_showing(&session, cx) {
                workspace.update(cx, |it, cx| it.show_chat_panel(&panel, window, cx));
            }
        });
    });
}
