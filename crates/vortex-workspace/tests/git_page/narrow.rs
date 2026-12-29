//! The Git page in less room than it wants: the history never lies over the
//! changes, the bar over the diff stays one line high, and a narrow page
//! shows its list or its diff, not a slice of both.

use std::time::Duration;

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, ElementId, Pixels, TestAppContext, px, size,
};

use super::super::project::*;

fn bounds(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    id: impl Into<ElementId>,
) -> Bounds<Pixels> {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find(id).bounds()
    })
    .expect("window")
}

fn resize(cx: &mut TestAppContext, window: AnyWindowHandle, width: f32) {
    cx.simulate_window_resize(window, size(px(width), px(800.)));
    cx.run_until_parked();
    // What the first frame measures, the next one goes by.
    for _ in 0..2 {
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .expect("window");
        cx.run_until_parked();
    }
}

async fn shows(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.wait_for(window, Duration::from_secs(5), move |window, _| {
        window.try_find(id).is_some()
    })
    .await;
}

#[gpui_kit::test]
async fn a_long_history_leaves_the_changes_and_the_commit_box_their_room(cx: &mut TestAppContext) {
    let dir = changed_project();
    let root = dir.path();
    for at in 0..40 {
        let message = format!("commit {at}");
        git(root, &["commit", "-q", "--allow-empty", "-m", &message]);
    }
    for at in 0..12 {
        std::fs::write(root.join(format!("new-{at}.txt")), "new\n").expect("write");
    }
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    shows(cx, window, "git-history").await;
    resize(cx, window, 1280.);
    let list = bounds(cx, window, "git-changes");
    let commit = bounds(cx, window, "git-commit-box");
    let history = bounds(cx, window, "git-history");
    assert!(
        commit.bottom() <= history.top(),
        "{commit:?} is over {history:?}"
    );
    assert!(list.bottom() <= history.top(), "{list:?} {history:?}");
    assert!(history.bottom() <= px(800.), "{history:?}");
}

#[gpui_kit::test]
async fn the_bar_over_the_diff_keeps_one_line_and_loses_nothing(cx: &mut TestAppContext) {
    let dir = changed_project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    shows(cx, window, "git-diff-toolbar").await;
    click(cx, window, "side-maximize");
    resize(cx, window, 1600.);
    let wide = bounds(cx, window, "git-diff-toolbar").size.height;
    assert!(!has(cx, window, "git-diff-more"), "all of it shows");
    click(cx, window, "side-maximize");
    for width in [1280., 900., 640.] {
        resize(cx, window, width);
        if !has(cx, window, "git-diff-toolbar") {
            click(cx, window, "git-change-unstaged-README.md");
        }
        let bar = bounds(cx, window, "git-diff-toolbar");
        assert_eq!(bar.size.height, wide, "at {width}");
    }
    let bar = bounds(cx, window, "git-diff-toolbar");
    let more = bounds(cx, window, "git-diff-more");
    assert!(more.right() <= bar.right(), "{more:?} {bar:?}");
    click(cx, window, "git-diff-more");
    click_label(cx, window, "Open in Files (Enter)");
    assert!(has(cx, window, "editor-pane"), "the menu's item opens it");
}

#[gpui_kit::test]
async fn a_narrow_page_goes_between_the_list_and_the_diff(cx: &mut TestAppContext) {
    let dir = changed_project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    shows(cx, window, "git-diff").await;
    resize(cx, window, 640.);
    let both =
        |cx: &mut TestAppContext| (has(cx, window, "git-changes"), has(cx, window, "git-diff"));
    let first = both(cx);
    assert!(first.0 != first.1, "one of the two: {first:?}");
    click(cx, window, "side-toggle-list");
    assert_eq!(both(cx), (first.1, first.0), "the other one");
    if !has(cx, window, "git-changes") {
        click(cx, window, "side-toggle-list");
    }
    click(cx, window, "git-change-unstaged-README.md");
    shows(cx, window, "git-diff").await;
    assert!(!has(cx, window, "git-changes"), "picking goes to the diff");

    click(cx, window, "side-toggle-diff");
    assert_eq!(both(cx), (true, false), "the diff's button goes back too");

    resize(cx, window, 1280.);
    assert_eq!(both(cx), (true, true), "both once there is room");
}
