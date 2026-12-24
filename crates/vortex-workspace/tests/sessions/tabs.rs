//! Splits, closing the rest, reopening and moving tabs between windows.

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext, px, size};

use super::open;
use crate::common::{Stored, chats, click, labels, no_accounts, open_another, open_in, pick};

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

/// Runs the command named `label` from the palette.
fn run(cx: &mut TestAppContext, window: AnyWindowHandle, label: &str) {
    update(cx, window, |window, cx| window.press("f1", cx));
    update(cx, window, |window, cx| window.input(label, cx));
    update(cx, window, |window, cx| window.press("enter", cx));
}

fn tabs(cx: &mut TestAppContext, window: AnyWindowHandle) -> usize {
    update(cx, window, |window, _| {
        window.find_all("chat-tab-title").len()
    })
}

/// The groups' widths, from the left.
fn widths(cx: &mut TestAppContext, window: AnyWindowHandle) -> Vec<f32> {
    let mut shown = chats(cx, window);
    shown.sort_by(|a, b| f32::from(a.origin.x).total_cmp(&f32::from(b.origin.x)));
    shown.iter().map(|it| f32::from(it.size.width)).collect()
}

fn message(cx: &mut TestAppContext, window: AnyWindowHandle, text: &str) {
    click(cx, window, "chat-composer");
    update(cx, window, |window, cx| window.input(text, cx));
    update(cx, window, |window, cx| window.press("enter", cx));
}

#[gpui_kit::test]
fn splits_share_the_row_evenly(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    run(cx, window, "Split Session Right");
    run(cx, window, "Split Session Right");
    let shown = widths(cx, window);
    assert_eq!(shown.len(), 3);
    let (least, most) = shown.iter().fold((f32::MAX, 0_f32), |(least, most), it| {
        (least.min(*it), most.max(*it))
    });
    assert!(most - least < 4., "{shown:?}");
}

#[gpui_kit::test]
fn a_split_with_no_room_beside_goes_below(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    cx.simulate_window_resize(window, size(px(660.), px(800.)));
    cx.run_until_parked();
    run(cx, window, "Split Session Right");
    let shown = chats(cx, window);
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0].origin.x, shown[1].origin.x, "one above the other");
    assert_ne!(shown[0].origin.y, shown[1].origin.y);
}

#[gpui_kit::test]
fn a_closed_session_reopens_where_its_tab_was(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    pick(cx, window, "s-new");
    click(cx, window, "chat-new-tab");
    pick(cx, window, "s-old");
    run(cx, window, "Previous Session");
    assert!(labels(cx, window, "Fix the build") > 0, "in front");
    run(cx, window, "Close Session");
    assert_eq!(tabs(cx, window), 1);
    run(cx, window, "Reopen Closed Session");
    assert_eq!(tabs(cx, window), 2);
    let first = update(cx, window, |window, _| {
        let named = |label: &'static str| {
            let found = window.find_all_by_label(label);
            found.first().map(|it| it.bounds().origin.x)
        };
        [
            named("Conversation: Fix the build"),
            named("Conversation: Plan the release"),
        ]
    });
    assert!(first[0].is_some() && first[0] < first[1], "{first:?}");
}

#[gpui_kit::test]
fn the_others_close_at_once_but_ask_for_one_at_work(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    click(cx, window, "chat-new-tab");
    click(cx, window, "chat-new-tab");
    run(cx, window, "Close Other Sessions");
    assert_eq!(tabs(cx, window), 1);
    message(cx, window, "work");
    click(cx, window, "chat-new-tab");
    run(cx, window, "Close Other Sessions");
    assert_eq!(tabs(cx, window), 2, "one is at work");
    click(cx, window, "ok");
    assert_eq!(tabs(cx, window), 1);
}

#[gpui_kit::test]
fn a_session_goes_to_another_window(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    let folder = tempfile::tempdir().expect("temp dir");
    let there = open_another(
        cx,
        Stored::default(),
        no_accounts(),
        Some(folder.path().to_owned()),
        |workspace| workspace,
    );
    pick(cx, window, "s-new");
    update(cx, window, |window, cx| {
        window.right_click("chat-tab-title", cx);
    });
    update(cx, window, |window, cx| {
        // After those for a new session, a split and a new window.
        window.within("popup-menu").click(5_usize, cx);
    });
    assert_eq!(tabs(cx, there), 2);
    assert!(labels(cx, there, "Conversation: Fix the build") > 0);
    assert_eq!(chats(cx, window).len(), 0, "it left");
}

#[gpui_kit::test]
fn a_tab_whose_folder_is_away_stays_and_comes_back(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("temp dir");
    let layouts = dir.path().join("layouts.json");
    let (folder, away) = (dir.path().join("field-notes"), dir.path().join("away"));
    std::fs::create_dir(&folder).expect("folder");
    let again = |cx: &mut TestAppContext, folder| {
        let kept = Some(layouts.clone());
        open_in(cx, Stored::default(), kept, no_accounts(), folder)
    };
    let window = again(cx, Some(folder.clone()));
    pick(cx, window, "s-new");
    std::fs::rename(&folder, &away).expect("taken away");
    let window = again(cx, None);
    let page = |cx: &mut TestAppContext, window| {
        update(cx, window, |window, _| {
            window.try_find("missing-session").is_some()
        })
    };
    assert!(page(cx, window), "said rather than left out");
    click(cx, window, "missing-again");
    assert!(page(cx, window), "still away");
    // Kept through another run without it.
    let window = again(cx, None);
    assert!(page(cx, window));
    std::fs::rename(&away, &folder).expect("back");
    click(cx, window, "missing-again");
    assert!(!page(cx, window));
    assert!(labels(cx, window, "Conversation: Fix the build") > 0);
    assert_eq!(tabs(cx, window), 1);
}

#[gpui_kit::test]
fn the_palette_and_the_header_lead_to_a_session(cx: &mut TestAppContext) {
    let window = open(cx, Stored::default());
    pick(cx, window, "s-new");
    message(cx, window, "ask:first");
    click(cx, window, "chat-new-tab");
    let waiting = |cx: &mut TestAppContext| {
        update(cx, window, |window, _| {
            window.try_find("permission-prompt").is_some()
        })
    };
    assert!(!waiting(cx), "another session is shown");
    click(cx, window, "window-waiting");
    assert!(waiting(cx));
    run(cx, window, "Next Session");
    assert!(!waiting(cx));
    run(cx, window, "fix the build");
    assert!(waiting(cx), "by its name");
}
