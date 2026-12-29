//! The Git page in less room than it wants: the history never lies over the
//! changes.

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
