//! The conversations held in the project's worktrees are listed with its
//! own, and open in the worktree.

use std::{process::Command, time::Duration};

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{ElementId, TestAppContext};

use super::super::common::{Stored, WORKTREE, chats, click, no_accounts, open_in};
use super::last_resume;

#[gpui_kit::test]
async fn a_conversation_held_in_a_worktree_opens_there(cx: &mut TestAppContext) {
    let (dir, data) = (
        tempfile::tempdir().expect("tempdir"),
        tempfile::tempdir().expect("tempdir"),
    );
    let root = vortex_sys::canonical(dir.path()).expect("canonical");
    let identity = ["-c", "user.name=V", "-c", "user.email=v@example.com"];
    let start = ["commit", "-q", "--allow-empty", "-m", "start"];
    for args in [vec!["init", "-q"], [&identity[..], &start].concat()] {
        let mut git = Command::new("git");
        let done = git.args(args).current_dir(&root).status().expect("git");
        assert!(done.success());
    }
    let tree = vortex_sys::canonical(data.path())
        .expect("canonical")
        .join(WORKTREE);
    vortex_git::create_worktree(&root, &tree, "kept", None).expect("worktree");

    let backend = Stored::default();
    let window = open_in(cx, backend.clone(), None, no_accounts(), Some(root));
    click(cx, window, "chat-title");
    let row = ElementId::Name("conversation-s-tree".into());
    cx.wait_for(window, Duration::from_secs(5), move |window, _| {
        window.try_find(row.clone()).is_some()
    })
    .await;
    click(cx, window, "conversation-s-tree");
    assert_eq!(chats(cx, window).len(), 1, "in front, in a tab of its own");
    assert_eq!(last_resume(&backend).as_deref(), Some("s-tree"));
    let folder = backend.0.borrow().last().map(|spec| spec.cwd.clone());
    assert_eq!(folder, Some(tree));
}
