//! More sessions than their strip has room for: the shown one's tab stays in
//! view, and a list at the strip's end leads to every one.

use gpui_kit::test::{ElementSnapshot, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, Bounds, Pixels, TestAppContext, px, size};

use super::open;
use crate::common::{Stored, click, no_accounts, open_in, pick};

fn update<R>(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> R,
) -> R {
    let result = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            act(window, cx)
        })
        .expect("window");
    cx.run_until_parked();
    result
}

fn has(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    update(cx, window, |window, _| window.try_find(id).is_some())
}

/// Where the shown session's tab is, and the strip it has to be in.
fn shown_tab(cx: &mut TestAppContext, window: AnyWindowHandle) -> (Bounds<Pixels>, Pixels) {
    // What a frame measured moves the tabs in the next.
    for _ in 0..3 {
        update(cx, window, |_, _| {});
    }
    update(cx, window, |window, _| {
        let tab = window.find("chat-title").bounds();
        (tab, window.find("chat-all-tabs").bounds().left())
    })
}

/// A window with `count` sessions, the first one a stored conversation and
/// the last one shown.
fn crowded(cx: &mut TestAppContext, count: usize) -> AnyWindowHandle {
    let window = open(cx, Stored::default());
    pick(cx, window, "s-new");
    for _ in 1..count {
        click(cx, window, "chat-new-tab");
    }
    window
}

#[gpui_kit::test]
fn the_shown_tab_stays_in_view_as_the_strip_narrows(cx: &mut TestAppContext) {
    let window = crowded(cx, 7);
    assert!(!has(cx, window, "chat-all-tabs"), "all of them fit");
    cx.simulate_window_resize(window, size(px(900.), px(800.)));
    cx.run_until_parked();
    let (tab, end) = shown_tab(cx, window);
    assert!(tab.right() <= end, "{tab:?} before {end:?}");
    assert!(tab.size.width >= px(60.), "{tab:?} can be read");
}

#[gpui_kit::test]
fn a_list_leads_to_the_sessions_out_of_sight(cx: &mut TestAppContext) {
    let window = crowded(cx, 14);
    let first = |cx: &mut TestAppContext| {
        update(cx, window, |window, _| {
            let named = window.find_all_by_label("Session: Fix the build");
            named.first().map(ElementSnapshot::bounds)
        })
    };
    let (chat, tab) = (
        update(cx, window, |window, _| window.find("chat").bounds()),
        first(cx).expect("drawn, out of sight"),
    );
    assert!(tab.right() < chat.left(), "{tab:?} is scrolled away");

    click(cx, window, "chat-all-tabs");
    update(cx, window, |window, cx| {
        window.within("popup-menu").click(0_usize, cx);
    });
    let (tab, end) = shown_tab(cx, window);
    assert_eq!(
        Some(tab.left()),
        first(cx).map(|it| it.left()),
        "it is shown"
    );
    assert!(tab.left() >= chat.left() && tab.right() <= end, "{tab:?}");
}

#[gpui_kit::test]
fn the_session_worked_in_comes_back_in_front(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("temp dir");
    let layouts = dir.path().join("layouts.json");
    let again = |cx: &mut TestAppContext| {
        let folder = Some(env!("CARGO_MANIFEST_DIR").into());
        open_in(
            cx,
            Stored::default(),
            Some(layouts.clone()),
            no_accounts(),
            folder,
        )
    };
    let window = again(cx);
    // New sessions, which are all alike, around the one conversation.
    click(cx, window, "chat-new-tab");
    pick(cx, window, "s-new");
    click(cx, window, "chat-new-tab");
    click(cx, window, "chat-new-tab");
    let place = |cx: &mut TestAppContext, window| {
        update(cx, window, |window, _| {
            let front = window.find("chat-title").bounds().left();
            let tabs = window.find_all("chat-tab-title");
            tabs.iter()
                .filter(|tab| tab.bounds().left() < front)
                .count()
        })
    };
    assert_eq!(place(cx, window), 4);
    let window = again(cx);
    assert_eq!(place(cx, window), 4, "the last, not one that looks like it");
    update(cx, window, |window, cx| window.press("ctrl-shift-tab", cx));
    update(cx, window, |window, cx| window.press("ctrl-shift-tab", cx));
    assert_eq!(place(cx, window), 2);
    let window = again(cx);
    assert_eq!(place(cx, window), 2, "the conversation");
}
