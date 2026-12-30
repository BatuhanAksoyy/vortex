//! The conversations held in the project's worktrees are listed with its
//! own, and open in the worktree, which is made again if it went.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, App, AppContext as _, ElementId, TestAppContext, Window};

use super::super::common::{Stored, WORKTREE, chats, click, no_accounts, open_in, open_with};
use super::last_resume;

const WAIT: Duration = Duration::from_secs(5);
const ROW: &str = "conversation-s-tree";
const REOPEN: &str = if cfg!(target_os = "macos") {
    "cmd-shift-t"
} else {
    "ctrl-shift-t"
};

/// A repository, and a worktree of it in `data` that holds a conversation.
fn with_worktree(data: &Path) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = vortex_sys::canonical(dir.path()).expect("canonical");
    let identity = ["-c", "user.name=V", "-c", "user.email=v@example.com"];
    let start = ["commit", "-q", "--allow-empty", "-m", "start"];
    for args in [vec!["init", "-q"], [&identity[..], &start].concat()] {
        let mut git = Command::new("git");
        let done = git.args(args).current_dir(&root).status().expect("git");
        assert!(done.success());
    }
    let tree = vortex_sys::canonical(data)
        .expect("canonical")
        .join(WORKTREE);
    vortex_git::create_worktree(&root, &tree, "kept", None).expect("worktree");
    (dir, root, tree)
}

async fn open_the_kept(cx: &mut TestAppContext, window: AnyWindowHandle) {
    click(cx, window, "chat-title");
    let row = ElementId::Name(ROW.into());
    cx.wait_for(window, WAIT, move |window, _| {
        window.try_find(row.clone()).is_some()
    })
    .await;
    click(cx, window, ROW);
}

#[gpui_kit::test]
async fn a_conversation_held_in_a_worktree_opens_there(cx: &mut TestAppContext) {
    let data = tempfile::tempdir().expect("tempdir");
    let (_dir, root, tree) = with_worktree(data.path());
    let backend = Stored::default();
    let window = open_in(cx, backend.clone(), None, no_accounts(), Some(root));
    open_the_kept(cx, window).await;
    assert_eq!(chats(cx, window).len(), 1, "in front, in a tab of its own");
    assert_eq!(last_resume(&backend).as_deref(), Some("s-tree"));
    let folder = backend.0.borrow().last().map(|spec| spec.cwd.clone());
    assert_eq!(folder, Some(tree));
}

/// With nothing done in it a worktree goes as its tab closes. What was said
/// there has a way back all the same, and goes on in the same folder.
#[gpui_kit::test]
async fn a_conversation_comes_back_with_the_worktree_it_lost(cx: &mut TestAppContext) {
    let data = tempfile::tempdir().expect("tempdir");
    let (_dir, root, tree) = with_worktree(data.path());
    let backend = Stored::default();
    let layout = data.path().join("layout.json");
    let window = open_with(cx, backend.clone(), no_accounts(), Some(root), move |it| {
        it.keeping_data_beside(&layout)
    });
    open_the_kept(cx, window).await;
    for by_key in [true, false] {
        let started = backend.0.borrow().len();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.within("tab-bar").click(("close-tab", 1_usize), cx);
        })
        .expect("window");
        cx.wait_for(window, WAIT, |_, _| !tree.exists()).await;
        if by_key {
            let press = |_, window: &mut Window, cx: &mut App| window.press(REOPEN, cx);
            cx.update_window(window, press).expect("window");
            cx.run_until_parked();
        } else {
            open_the_kept(cx, window).await;
        }
        cx.wait_for(window, WAIT, |_, _| backend.0.borrow().len() > started)
            .await;
        assert_eq!(last_resume(&backend).as_deref(), Some("s-tree"));
        let folder = backend.0.borrow().last().map(|spec| spec.cwd.clone());
        assert_eq!(folder.as_ref(), Some(&tree));
        assert!(tree.join(".git").exists(), "made again");
    }
}
