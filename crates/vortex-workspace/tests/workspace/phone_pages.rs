//! What a phone reads and does of a session's project: files its rows name,
//! what is not committed, and committing and pushing that.

use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

use gpui_kit::test::TestAppContextExt as _;
use gpui_kit::{AnyWindowHandle, Entity, TestAppContext};
use vortex_remote::{FromPhone, ToPhone};
use vortex_workspace::RemoteHub;

use super::super::project::*;

const WAIT: Duration = Duration::from_secs(10);

/// A window with a phone there, and what that phone is told.
pub struct Phone {
    pub window: AnyWindowHandle,
    hub: Entity<RemoteHub>,
    told: async_channel::Receiver<ToPhone>,
    /// Where the window keeps its data.
    _data: tempfile::TempDir,
}

impl Phone {
    pub fn beside(cx: &mut TestAppContext, root: &Path) -> Self {
        let data = tempfile::tempdir().expect("data");
        let (window, _) = open_workspace_keeping(cx, root.to_path_buf(), Some(data.path()));
        let hub = cx.update(|cx| vortex_workspace::remote_hub(cx));
        let told = hub.update(cx, |hub, _| hub.overhear());
        Self {
            window: window.into(),
            hub,
            told,
            _data: data,
        }
    }

    pub fn session(&self, cx: &TestAppContext) -> String {
        self.hub.read_with(cx, |hub, _| hub.session_ids()).remove(0)
    }

    pub fn asks(&self, cx: &mut TestAppContext, message: FromPhone) {
        self.hub.update(cx, |hub, cx| hub.handle(message, cx));
        cx.run_until_parked();
    }

    pub fn hub(&self) -> &Entity<RemoteHub> {
        &self.hub
    }

    /// The first thing told from now on that `wanted` takes something of.
    pub async fn hears<T: 'static>(
        &self,
        cx: &mut TestAppContext,
        wanted: impl Fn(ToPhone) -> Option<T> + 'static,
    ) -> T {
        let found = Rc::new(RefCell::new(None));
        let (told, keeps) = (self.told.clone(), found.clone());
        cx.wait_for(self.window, WAIT, move |_, _| {
            while keeps.borrow().is_none()
                && let Ok(message) = told.try_recv()
            {
                *keeps.borrow_mut() = wanted(message);
            }
            keeps.borrow().is_some()
        })
        .await;
        found.take().expect("heard")
    }

    async fn hears_why(&self, cx: &mut TestAppContext) -> String {
        self.hears(cx, |told| match told {
            ToPhone::Refused { text } => Some(text),
            _ => None,
        })
        .await
    }

    async fn page(&self, cx: &mut TestAppContext, wanted: &'static str) -> (String, bool) {
        self.hears(cx, move |told| match told {
            ToPhone::Page {
                key, text, picture, ..
            } if key == wanted => Some((text, picture.is_some())),
            _ => None,
        })
        .await
    }
}

fn last_message(root: &Path) -> String {
    let log = std::process::Command::new("git")
        .args(["log", "-1", "--format=%s", "main"])
        .current_dir(root)
        .output()
        .expect("git");
    String::from_utf8_lossy(&log.stdout).trim().to_owned()
}

#[gpui_kit::test]
async fn a_file_of_the_project_is_read_and_no_other(cx: &mut TestAppContext) {
    let dir = changed_project();
    let root = dir.path();
    std::fs::write(root.join(".gitignore"), "notes.txt\n").expect("write");
    std::fs::write(root.join("notes.txt"), "mine\n").expect("write");
    std::fs::write(root.join(".env"), "KEY=1\n").expect("write");
    std::fs::write(root.join("shot.png"), b"\x89PNG\0").expect("write");
    let outside = tempfile::tempdir().expect("tempdir");
    std::fs::write(outside.path().join("other.txt"), "other\n").expect("write");
    let phone = Phone::beside(cx, root);
    let session = phone.session(cx);
    let file = |path: &str| FromPhone::File {
        session: session.clone(),
        path: path.to_owned(),
    };
    phone.asks(cx, file("README.md"));
    let (text, picture) = phone.page(cx, "file:README.md").await;
    assert_eq!((text.as_str(), picture), ("# changed\n", false));
    phone.asks(cx, file("shot.png"));
    let (_, picture) = phone.page(cx, "file:shot.png").await;
    assert!(picture, "a picture is fetched in pieces after its page");
    let other = outside.path().join("other.txt");
    for (path, why) in [
        ("notes.txt", "git ignores it"),
        (".env", "it may hold secrets"),
        (&*other.to_string_lossy(), "it is outside the project"),
        ("gone.rs", "is not in the project any more"),
    ] {
        phone.asks(cx, file(path));
        let said = phone.hears_why(cx).await;
        assert!(said.contains(why), "{path}: {said}");
    }
}

fn changes(told: ToPhone) -> Option<vortex_remote::Changes> {
    match told {
        ToPhone::Changes(changes) => Some(*changes),
        _ => None,
    }
}

fn done(told: ToPhone) -> Option<String> {
    match told {
        ToPhone::Done { text } => Some(text),
        _ => None,
    }
}

/// Two changed files, and a remote they can be pushed to.
fn pushable() -> (tempfile::TempDir, tempfile::TempDir) {
    let dir = changed_project();
    let remote = tempfile::tempdir().expect("tempdir");
    git(remote.path(), &["init", "-q", "--bare"]);
    let at = remote.path().to_string_lossy();
    git(dir.path(), &["remote", "add", "origin", &at]);
    (dir, remote)
}

#[gpui_kit::test]
async fn what_is_not_committed_is_listed_with_its_lines(cx: &mut TestAppContext) {
    let (dir, _remote) = pushable();
    let phone = Phone::beside(cx, dir.path());
    let session = phone.session(cx);
    let ask = FromPhone::Changes {
        session: session.clone(),
    };
    phone.asks(cx, ask);
    let shown = phone.hears(cx, changes).await;
    let paths: Vec<&str> = shown.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["README.md", "src/main.rs"]);
    assert_eq!(shown.branch, "main");
    assert!(shown.pushes && shown.protected);
    let ask = FromPhone::Change {
        session,
        path: "README.md".into(),
    };
    phone.asks(cx, ask);
    let (diff, _) = phone.page(cx, "change:README.md").await;
    assert!(diff.contains("+# changed"), "{diff}");
}

#[gpui_kit::test]
async fn chosen_files_are_committed_and_the_branch_pushed(cx: &mut TestAppContext) {
    let (dir, remote) = pushable();
    let phone = Phone::beside(cx, dir.path());
    let session = phone.session(cx);
    let commit = |files: &[&str]| FromPhone::MakeCommit {
        session: session.clone(),
        files: files.iter().map(|&file| file.to_owned()).collect(),
        message: "Change it".to_owned(),
    };
    phone.asks(cx, commit(&[]));
    assert!(phone.hears_why(cx).await.contains("no file was chosen"));
    phone.asks(cx, commit(&["README.md"]));
    assert!(phone.hears(cx, done).await.starts_with("Committed "));
    assert_eq!(last_message(dir.path()), "Change it");
    let left = phone.hears(cx, changes).await;
    assert_eq!(left.files.len(), 1, "the other file is still changed");
    let push = |sure| FromPhone::Push {
        session: session.clone(),
        sure,
    };
    phone.asks(cx, push(false));
    assert!(phone.hears_why(cx).await.contains("main is protected"));
    phone.asks(cx, push(true));
    assert_eq!(phone.hears(cx, done).await, "Pushed main.");
    assert_eq!(last_message(remote.path()), "Change it");
}
