//! What a worktree's tab says when its work cannot be merged, and when it
//! closes with work in it.

use std::time::Duration;

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, TestAppContext};

use super::super::project::*;
use super::{close_worktree_tab, made, open_worktree_chat};

const WAIT: Duration = Duration::from_secs(5);

#[gpui_kit::test]
async fn a_merge_that_clashes_names_the_file_in_the_strip(cx: &mut TestAppContext) {
    let (dir, data) = (changed_project(), tempfile::tempdir().expect("tempdir"));
    let root = dir.path();
    let window = open_worktree_chat(cx, root, data.path()).await;
    let tree = made(data.path());
    std::fs::write(tree.join("README.md"), "# by the agent\n").expect("write");
    for folder in [root, tree.as_path()] {
        git(folder, &["commit", "-qam", "Change the title"]);
    }
    click(cx, window, "chat-worktree-merge");
    cx.wait_for(window, WAIT, |window, _| {
        window.try_find("chat-worktree-error").is_some()
    })
    .await;
    let said = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let error = window.find("chat-worktree-error");
            error.label().unwrap_or_default().to_string()
        })
        .expect("window");
    assert!(said.contains("README.md"), "{said}");
    assert!(has(cx, window, "chat-worktree-merge"), "to try again");
    assert!(tree.exists());
}

#[gpui_kit::test]
async fn closing_a_worktree_with_work_says_where_it_is(cx: &mut TestAppContext) {
    let (dir, data) = (changed_project(), tempfile::tempdir().expect("tempdir"));
    let window = open_worktree_chat(cx, dir.path(), data.path()).await;
    std::fs::write(made(data.path()).join("agent.txt"), "work\n").expect("write");
    close_worktree_tab(cx, window);
    let mut said = false;
    for _ in 0..100 {
        cx.executor().timer(Duration::from_millis(50)).await;
        said = cx
            .update_window(window, |_, window, cx| shows_notice(window, cx))
            .expect("window");
        if said {
            break;
        }
    }
    assert!(said, "the user is told");
}

#[gpui_kit::test]
async fn a_worktree_starts_from_the_branch_and_name_given(cx: &mut TestAppContext) {
    let (dir, data) = (changed_project(), tempfile::tempdir().expect("tempdir"));
    let root = dir.path();
    git(root, &["branch", "older"]);
    git(root, &["commit", "-qam", "Newer"]);
    let (window, _) = open_workspace_keeping(cx, root.to_path_buf(), Some(data.path()));
    let window = window.into();
    click(cx, window, "chat-worktree-from");
    cx.wait_for(window, WAIT, |window, _| {
        window.try_find("new-worktree").is_some()
    })
    .await;
    type_text(cx, window, "look at login");
    press(cx, window, "enter");
    cx.wait_for(window, WAIT, |window, _| {
        window.try_find("chat-worktree").is_some()
    })
    .await;
    let tree = made(data.path());
    assert_eq!(tree.file_name(), Some("look-at-login".as_ref()));
    assert!(super::branches(root).contains("vortex/look-at-login"));
    // It is there to go on in, from the first tab.
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.within("tab-bar").click(0_usize, cx);
    })
    .expect("window");
    cx.run_until_parked();
    click(cx, window, "chat-worktree-from");
    cx.wait_for(window, WAIT, |window, _| {
        window.try_find("worktrees-there").is_some()
    })
    .await;
}

fn shows_notice(window: &mut gpui_kit::Window, cx: &mut gpui_kit::App) -> bool {
    use gpui_kit::component::WindowExt as _;
    !window.notifications(cx).is_empty()
}
