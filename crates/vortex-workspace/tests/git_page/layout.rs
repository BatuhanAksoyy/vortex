//! The Git page's layout: long names cut short, the diff closed and kept
//! closed, and the history's graph of every branch.

use std::time::Duration;

use gpui_kit::test::{TestAppContextExt, TestQueryExt, TestWindowExt};
use gpui_kit::{AppContext as _, ElementId, TestAppContext, px};

use super::super::project::*;

#[gpui_kit::test]
async fn a_long_branch_name_is_cut_short_in_its_row(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    let branch = format!("feature/{}", "very-long-name-".repeat(12));
    git(root, &["init", "-q", "-b", &branch]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "start"]);
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find("git-branch").is_some()
    })
    .await;
    let (list, refresh) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let list = window.find("git-changes").bounds();
            (list, window.find("git-refresh").bounds())
        })
        .expect("window");
    assert!(
        refresh.right() <= list.right(),
        "the row's last button {refresh:?} stays in the list {list:?}"
    );
    click(cx, window, "git-branch");
    let item = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window
                .find(ElementId::Name(format!("menu-label-{branch}").into()))
                .bounds()
        })
        .expect("window");
    assert!(
        item.size.width <= px(320.),
        "cut short in the menu: {item:?}"
    );
}

#[gpui_kit::test]
async fn the_diff_closes_leaving_the_list_the_whole_page(cx: &mut TestAppContext) {
    let dir = changed_project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find("git-diff").is_some()
    })
    .await;
    click(cx, window, "side-toggle-diff");
    assert!(!has(cx, window, "git-diff"), "closed");
    let (page, list) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let page = window.find("git-page").bounds().size.width;
            (page, window.find("git-sides").bounds().size.width)
        })
        .expect("window");
    assert_eq!(list, page, "the list fills the page");
    click(cx, window, "side-toggle-list");
    assert!(has(cx, window, "git-diff"), "one side always stays");
    assert!(!has(cx, window, "git-changes"));
    click(cx, window, "side-toggle-diff");
    assert!(has(cx, window, "git-changes"), "the list again");
    assert!(!has(cx, window, "git-diff"));
}

#[gpui_kit::test]
async fn picking_a_change_shows_the_diff_that_was_put_away(cx: &mut TestAppContext) {
    let dir = changed_project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find("git-diff").is_some()
    })
    .await;
    click(cx, window, "side-toggle-diff");
    assert!(!has(cx, window, "git-diff"), "put away");
    click(cx, window, "git-change-unstaged-README.md");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find("git-diff").is_some()
    })
    .await;
    assert!(has(cx, window, "git-diff"), "shown for what was picked");
}

#[gpui_kit::test]
async fn the_history_can_be_dragged_down_to_its_heading(cx: &mut TestAppContext) {
    let dir = changed_project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find("git-history").is_some()
    })
    .await;
    let history = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find("git-history").bounds()
        })
        .expect("window")
    };
    let before = history(cx);
    let grip = gpui_kit::point(before.center().x, before.top() + px(2.));
    let down = gpui_kit::point(grip.x, before.bottom() - px(8.));
    cx.update_window(window, |_, window, cx| window.drag(grip, down, cx))
        .expect("window");
    let after = history(cx);
    assert!(
        after.size.height < px(100.),
        "{:?} is shorter than the default least of 100",
        after.size.height
    );
}

#[gpui_kit::test]
async fn the_changes_get_the_height_they_need(cx: &mut TestAppContext) {
    let dir = changed_project();
    let root = dir.path();
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find("git-history").is_some()
    })
    .await;
    let heights = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            ["git-changes", "git-history"].map(|id| window.find(id).bounds().size.height)
        })
        .expect("window")
    };
    let [changes, history] = heights(cx);
    assert!(
        history > changes,
        "two files need little: {changes:?}, {history:?}"
    );
    for at in 0..40 {
        std::fs::write(root.join(format!("new{at}.txt")), "new\n").expect("write");
    }
    click(cx, window, "git-refresh");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find("git-change-untracked-new0.txt").is_some()
    })
    .await;
    let [changes, history] = heights(cx);
    assert!(
        changes > history,
        "many need more: {changes:?}, {history:?}"
    );
    assert!(history >= px(100.), "some commits stay: {history:?}");
    click(cx, window, "git-history-heading");
    let [_, folded] = heights(cx);
    assert!(folded <= px(40.), "its heading alone: {folded:?}");
}

#[gpui_kit::test]
async fn what_is_put_away_stays_away_in_the_next_window(cx: &mut TestAppContext) {
    let dir = changed_project();
    let data = tempfile::tempdir().expect("data dir");
    let (window, _) = open_workspace_keeping(cx, dir.path().to_path_buf(), Some(data.path()));
    let window = window.into();
    click(cx, window, "activity-files");
    click_label(cx, window, "README.md");
    click(cx, window, "side-toggle-list");
    assert!(!has(cx, window, "files-tree"));
    click(cx, window, "activity-git");
    click(cx, window, "side-toggle-diff");
    // The panel is kept once it settles.
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    let (again, _) = open_workspace_keeping(cx, dir.path().to_path_buf(), Some(data.path()));
    let again = again.into();
    cx.wait_for(again, Duration::from_secs(5), |window, _| {
        window.try_find("git-changes").is_some()
    })
    .await;
    assert!(!has(cx, again, "git-diff"), "the diff stays away");
    click(cx, again, "activity-files");
    assert!(!has(cx, again, "files-tree"), "the tree stays away");
}

#[gpui_kit::test]
async fn the_history_holds_every_branch_and_opens_a_merge(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "start"]);
    for (branch, subject) in [("side", "side work"), ("loose", "loose work")] {
        git(root, &["switch", "-q", "-c", branch, "main"]);
        git(root, &["commit", "-q", "--allow-empty", "-m", subject]);
    }
    git(root, &["switch", "-q", "main"]);
    git(root, &["commit", "-q", "--allow-empty", "-m", "main work"]);
    git(
        root,
        &["merge", "-q", "--no-ff", "-m", "Merge side", "side"],
    );
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find_by_label("Merge side").is_some()
    })
    .await;
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find_by_label("loose work").is_some(),
            "a branch not merged is in the history too"
        );
        let at = window.find_by_label("Merge side").bounds().center();
        window.drag(at, at, cx);
    })
    .expect("window");
    cx.run_until_parked();
    assert!(has(cx, window, "git-commit-bar"), "the merge picked");
}

#[gpui_kit::test]
async fn a_commit_has_a_menu_that_copies_its_hash(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "start"]);
    let head = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .expect("run git");
    let hash = String::from_utf8_lossy(&head.stdout).trim().to_owned();
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find_by_label("start").is_some()
    })
    .await;
    let row = ElementId::Name(format!("git-commit-{hash}").into());
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.right_click(row, cx);
    })
    .expect("window");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("popup-menu").is_some(), "the menu opened");
        // Copy Hash, Copy Message.
        window.within("popup-menu").click(0usize, cx);
    })
    .expect("window");
    cx.run_until_parked();
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(hash.as_str()));
}

#[gpui_kit::test]
async fn hovering_a_commit_tells_who_made_it_and_how_much_it_changed(cx: &mut TestAppContext) {
    let dir = project();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "start"]);
    std::fs::write(root.join("README.md"), "# changed\n").expect("write");
    git(root, &["commit", "-q", "-a", "-m", "touch one file"]);
    let head = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .expect("run git");
    let row = format!(
        "git-commit-{}",
        String::from_utf8_lossy(&head.stdout).trim()
    );
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find_by_label("touch one file").is_some()
    })
    .await;
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.hover(row.clone(), cx);
    })
    .expect("window");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find_by_label("1 file changed, +1 −1").is_some()
    })
    .await;
}

#[gpui_kit::test]
async fn a_pushed_commit_keeps_its_subject_beside_its_branches(cx: &mut TestAppContext) {
    let dir = changed_project();
    let root = dir.path();
    let branch = "feature/offline-mode";
    let remote = tempfile::tempdir().expect("tempdir");
    git(remote.path(), &["init", "-q", "--bare"]);
    let remote_at = remote.path().to_string_lossy();
    git(root, &["remote", "add", "origin", &remote_at]);
    git(root, &["switch", "-q", "-c", branch]);
    git(root, &["push", "-q", "-u", "origin", branch]);
    git(root, &["commit", "-q", "--allow-empty", "-m", "Ahead"]);
    let (window, _) = open_workspace(cx, root.to_path_buf());
    let window = window.into();
    click(cx, window, "activity-git");
    cx.wait_for(window, Duration::from_secs(5), |window, _| {
        window.try_find("git-branch-name").is_some()
            && !window.find_all("git-commit-subject").is_empty()
    })
    .await;
    let (name, row, subjects) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let subjects = window.find_all("git-commit-subject");
            let subjects: Vec<_> = subjects.iter().map(|s| s.bounds().size.width).collect();
            let name = window.find("git-branch-name").bounds().size.width;
            (
                name,
                window.find("git-changes").bounds().size.width,
                subjects,
            )
        })
        .expect("window");
    assert_eq!(subjects.len(), 2);
    assert!(
        subjects.iter().all(|s| *s >= row / 3.),
        "{subjects:?} of {row:?}"
    );
    assert!(name >= px(70.), "the branch can be read: {name:?}");
}
