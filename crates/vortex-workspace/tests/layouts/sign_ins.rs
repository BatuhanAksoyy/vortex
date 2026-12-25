//! Which sign-in a session starts on: the one it was left with, also when
//! that is the usual one, and in another project the one used there.

use std::path::{Path, PathBuf};

use gpui_kit::{AnyWindowHandle, TestAppContext};
use vortex_accounts::Accounts;

use super::{
    super::common::{Stored, click, labels, open_in, pick},
    click_in, two_accounts,
};

type Env = Vec<(String, String)>;

struct Kept {
    dir: tempfile::TempDir,
    first: String,
    second: String,
}

impl Kept {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let (first, second) = two_accounts(dir.path());
        Self { dir, first, second }
    }

    fn accounts(&self) -> Accounts {
        Accounts::load(self.dir.path().to_owned()).expect("list")
    }

    fn env(&self, account: &str) -> Env {
        self.accounts().env(account)
    }

    fn open(&self, cx: &mut TestAppContext, folder: PathBuf) -> (Stored, AnyWindowHandle) {
        let backend = Stored::default();
        let layouts = Some(self.dir.path().join("layouts.json"));
        let window = open_in(cx, backend.clone(), layouts, self.accounts(), Some(folder));
        (backend, window)
    }
}

fn last(backend: &Stored) -> Env {
    let specs = backend.0.borrow();
    specs.last().map(|spec| spec.env.clone()).expect("started")
}

fn go_to(cx: &mut TestAppContext, window: AnyWindowHandle, folder: &Path) {
    click(cx, window, "chat-project");
    click(cx, window, "projects-browse");
    let chosen = folder.to_path_buf();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_usual_sign_in_chosen_by_hand_stays(cx: &mut TestAppContext) {
    let kept = Kept::new();
    let folder = || PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let (backend, window) = kept.open(cx, folder());
    pick(cx, window, "s-new");
    assert_eq!(last(&backend), kept.env(&kept.first), "the first one added");
    click(cx, window, "chat-account");
    click(cx, window, "chat-account-usual-claude");
    assert_eq!(last(&backend), Env::new());

    let started = |backend: &Stored| backend.0.borrow().len();
    let before = started(&backend);
    click(cx, window, "chat-split-right");
    assert!(started(&backend) > before);
    assert_eq!(last(&backend), Env::new(), "a new tab beside it");

    let hub = cx.update(|cx| vortex_workspace::remote_hub(cx));
    let from = hub.read_with(cx, |hub, _| hub.session_ids()).remove(0);
    let ask = vortex_remote::FromPhone::NewSession {
        from,
        harness: "claude".into(),
        account: String::new(),
    };
    let before = started(&backend);
    hub.update(cx, |hub, cx| hub.handle(ask, cx));
    cx.run_until_parked();
    assert!(started(&backend) > before);
    assert_eq!(last(&backend), Env::new(), "the phone's default account");

    let (backend, _) = kept.open(cx, folder());
    let specs = backend.0.borrow();
    let reopened = specs
        .iter()
        .find(|spec| spec.resume.as_deref() == Some("s-new"))
        .expect("resumed");
    assert_eq!(reopened.env, Env::new(), "after a restart");
}

#[gpui_kit::test]
fn a_conversation_says_that_its_account_was_removed_meanwhile(cx: &mut TestAppContext) {
    let kept = Kept::new();
    let folder = || PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let (_, window) = kept.open(cx, folder());
    pick(cx, window, "s-new");
    let gone = kept.first.clone();
    kept.accounts().remove(&gone).expect("removed");
    let (backend, window) = kept.open(cx, folder());
    assert_eq!(last(&backend), kept.env(&kept.second));
    let told = "Its account was removed; continuing with b@example.com";
    assert_eq!(labels(cx, window, told), 1);
}

#[gpui_kit::test]
fn a_project_goes_on_with_the_account_last_used_there(cx: &mut TestAppContext) {
    let kept = Kept::new();
    let root = vortex_sys::canonical(kept.dir.path()).expect("canonical");
    let [work, own] = ["work", "own"].map(|name| root.join(name));
    for folder in [&work, &own] {
        std::fs::create_dir(folder).expect("mkdir");
    }
    let (backend, window) = kept.open(cx, work.clone());
    let switch = |cx: &mut TestAppContext, account: &str| {
        click(cx, window, "chat-account");
        click_in(cx, window, format!("chat-account-{account}"));
    };
    switch(cx, &kept.second);
    assert_eq!(last(&backend), kept.env(&kept.second));
    // Blank, so it moves to the other folder.
    go_to(cx, window, &own);
    let specs = |backend: &Stored| {
        let specs = backend.0.borrow();
        specs
            .last()
            .map(|spec| (spec.cwd.clone(), spec.env.clone()))
    };
    let expected = (own.clone(), kept.env(&kept.second));
    assert_eq!(specs(&backend), Some(expected), "nothing known of it yet");
    switch(cx, &kept.first);

    go_to(cx, window, &work);
    let expected = (work, kept.env(&kept.second));
    assert_eq!(specs(&backend), Some(expected), "its own again");

    // Also with a tab of its own, after a restart.
    pick(cx, window, "s-new");
    go_to(cx, window, &own);
    let expected = (own, kept.env(&kept.first));
    assert_eq!(specs(&backend), Some(expected));
}
