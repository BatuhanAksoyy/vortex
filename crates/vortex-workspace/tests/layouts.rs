//! The chat layout kept across restarts: tabs, splits and the conversations
//! in them come back.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod layouts {
    use gpui_kit::TestAppContext;

    use gpui_kit::{AnyWindowHandle, App, AppContext as _, Window, test::TestWindowExt as _};
    use vortex_accounts::{Account, Accounts};
    use vortex_agent::{Effort, PermissionMode};

    use super::common::{
        Stored, chats, click, labels, no_accounts, open_in, open_with, pick, spawned,
    };

    mod sign_ins;

    fn resumed(backend: &Stored) -> Vec<String> {
        let specs = backend.0.borrow();
        specs
            .iter()
            .filter_map(|spec| spec.resume.clone())
            .collect()
    }

    #[gpui_kit::test]
    fn the_tabs_and_splits_come_back_after_a_restart(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let layouts = dir.path().join("layouts.json");
        let before = open_in(
            cx,
            Stored::default(),
            Some(layouts.clone()),
            no_accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        pick(cx, before, "s-new");
        click(cx, before, "chat-split-right");
        pick(cx, before, "s-old");

        let backend = Stored::default();
        let after = open_in(
            cx,
            backend.clone(),
            Some(layouts),
            no_accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        let shown = chats(cx, after);
        assert_eq!(shown.len(), 2, "both groups");
        assert!(shown[0].origin.x < shown[1].origin.x, "side by side");
        assert_eq!(resumed(&backend), ["s-new", "s-old"]);
        assert_eq!(spawned(&backend), 2, "no extra blank chat");
        assert!(labels(cx, after, "Fix the build") > 0, "shown");
        assert!(labels(cx, after, "Plan the release") > 0, "shown");
    }

    #[gpui_kit::test]
    fn the_last_window_comes_back_without_a_conversation_said(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let layouts = dir.path().join("layouts.json");
        let folder: std::path::PathBuf = env!("CARGO_MANIFEST_DIR").into();
        open_in(
            cx,
            Stored::default(),
            Some(layouts.clone()),
            no_accounts(),
            Some(folder.clone()),
        );

        let backend = Stored::default();
        let after = open_in(cx, backend.clone(), Some(layouts), no_accounts(), None);
        let start_page = cx
            .update_window(after, |_, window, cx| {
                window.render_frame(cx);
                !window.find_all("start-page").is_empty()
            })
            .expect("window");
        assert!(!start_page, "the folder, not the folder picker");
        assert_eq!(chats(cx, after).len(), 1);
        let cwd = backend.0.borrow().last().map(|spec| spec.cwd.clone());
        assert_eq!(cwd, Some(vortex_sys::canonical(&folder).expect("folder")));
    }

    #[gpui_kit::test]
    fn a_kept_conversation_no_longer_stored_is_left_out(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let layouts = dir.path().join("layouts.json");
        let root = env!("CARGO_MANIFEST_DIR");
        let kept = serde_json::json!({
            root: {
                "kind": "tabs",
                "active": 0,
                "chats": [{"session": "s-gone"}, {"session": "s-old"}],
            }
        });
        std::fs::write(&layouts, kept.to_string()).expect("write layouts");
        let backend = Stored::default();
        let window = open_in(
            cx,
            backend.clone(),
            Some(layouts),
            no_accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        assert_eq!(resumed(&backend), ["s-old"]);
        assert!(labels(cx, window, "Plan the release") > 0, "shown");
    }

    /// Another harness, whose CLI may be gone for a while.
    struct Away(std::rc::Rc<std::cell::Cell<bool>>);

    impl vortex_agent::AgentBackend for Away {
        fn name(&self) -> &'static str {
            "opencode"
        }

        fn spawn(&self, _: vortex_agent::SessionSpec) -> anyhow::Result<vortex_agent::Session> {
            Err(std::io::Error::from(std::io::ErrorKind::NotFound).into())
        }

        fn sign_in(&self, _: Vec<(String, String)>) -> anyhow::Result<vortex_agent::SignIn> {
            anyhow::bail!("no sign-in in this test")
        }

        fn past_sessions(
            &self,
            _: &std::path::Path,
        ) -> vortex_agent::Pending<Vec<vortex_agent::PastSession>> {
            let gone = || std::io::Error::from(std::io::ErrorKind::NotFound);
            let listed = (!self.0.get()).then(Vec::new).ok_or_else(gone);
            Box::pin(async move { Ok(listed?) })
        }

        fn past_messages(
            &self,
            _: &std::path::Path,
            _: &str,
        ) -> vortex_agent::Pending<Vec<vortex_agent::PastMessage>> {
            Box::pin(async { Err(std::io::Error::from(std::io::ErrorKind::NotFound).into()) })
        }
    }

    #[gpui_kit::test]
    fn tabs_of_an_agent_that_is_gone_for_a_while_stay(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let layouts = dir.path().join("layouts.json");
        let root = env!("CARGO_MANIFEST_DIR");
        let kept = serde_json::json!({
            root: {
                "kind": "tabs",
                "active": 1,
                "chats": [
                    {"session": "s-old", "agent": "claude"},
                    {"session": "o-one", "agent": "opencode"},
                ],
            }
        });
        std::fs::write(&layouts, kept.to_string()).expect("write layouts");
        let away = std::rc::Rc::new(std::cell::Cell::new(true));
        let start = |cx: &mut TestAppContext| {
            let claude = std::rc::Rc::new(Stored::default());
            let other = std::rc::Rc::new(Away(away.clone()));
            let offered = vortex_chat::Backends::new(claude.clone(), vec![other]);
            let layouts = layouts.clone();
            open_with(
                cx,
                (*claude).clone(),
                no_accounts(),
                Some(root.into()),
                move |workspace| workspace.offering(offered).keeping_layouts_in(layouts),
            )
        };
        let sessions = || {
            let text = std::fs::read_to_string(dir.path().join("layouts.json")).expect("read");
            ["s-old", "o-one"].map(|id| text.contains(id))
        };
        let window = start(cx);
        assert_eq!(sessions(), [true, true], "kept for the next start");
        let says = "Cannot open the session: entity not found";
        assert!(labels(cx, window, says) > 0, "it says why it is empty");
        // Its CLI is back and says that the conversation is gone.
        away.set(false);
        start(cx);
        assert_eq!(sessions(), [true, false]);
    }

    /// With tabs to bring back there is no project yet as the window opens.
    #[gpui_kit::test]
    fn the_file_vortex_is_started_with_opens_beside_the_kept_tabs(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let layouts = dir.path().join("layouts.json");
        let root = env!("CARGO_MANIFEST_DIR");
        let chats = serde_json::json!([{ "session": "s-old", "agent": "claude" }]);
        let kept = serde_json::json!({ root: { "kind": "tabs", "active": 0, "chats": chats } });
        std::fs::write(&layouts, kept.to_string()).expect("write layouts");
        let file = std::path::Path::new(root).join("Cargo.toml");
        let folder = Some(root.into());
        let window = open_with(cx, Stored::default(), no_accounts(), folder, |it| {
            it.showing_file(Some(file)).keeping_layouts_in(layouts)
        });
        let shown = |_, window: &mut Window, cx: &mut App| {
            window.render_frame(cx);
            window.try_find("editor-pane").is_some()
        };
        assert!(cx.update_window(window, shown).expect("window"));
    }

    /// Two added accounts kept in `dir`, and their ids.
    fn two_accounts(dir: &std::path::Path) -> (String, String) {
        let mut accounts = Accounts::load(dir.to_owned()).expect("list");
        let mut add = |email: &str| {
            let (id, _) = accounts.reserve("claude").expect("reserve");
            let account = Account {
                id: id.clone(),
                email: email.into(),
                plan: "Claude Pro".into(),
                agent: "claude".into(),
            };
            accounts.add(account).expect("add");
            id
        };
        (add("a@example.com"), add("b@example.com"))
    }

    fn click_in(cx: &mut TestAppContext, window: AnyWindowHandle, id: String) {
        cx.update_window(window, |_, window, cx| window.click(id, cx))
            .expect("window");
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn each_tab_comes_back_with_its_account(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let layouts = dir.path().join("layouts.json");
        let (first, second) = two_accounts(dir.path());
        let accounts = || Accounts::load(dir.path().to_owned()).expect("list");
        let first_run = Stored::default();
        let before = open_in(
            cx,
            first_run.clone(),
            Some(layouts.clone()),
            accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        pick(cx, before, "s-new");
        click(cx, before, "chat-account");
        click_in(cx, before, format!("chat-account-{second}"));
        click(cx, before, "chat-split-right");
        let started = first_run.0.borrow().last().map(|spec| spec.env.clone());
        assert_eq!(
            started,
            Some(accounts().env(&second)),
            "a new tab goes on with the account last used"
        );
        // The new tab is the right-hand pane; it moves to the first account.
        for id in ["chat-account".to_owned(), format!("chat-account-{first}")] {
            cx.update_window(before, |_, window, cx| {
                window.within(("resizable-panel", 1_usize)).click(id, cx);
            })
            .expect("window");
            cx.run_until_parked();
        }
        pick(cx, before, "s-old");

        let backend = Stored::default();
        open_in(
            cx,
            backend.clone(),
            Some(layouts),
            accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        let env = |session: &str| {
            let specs = backend.0.borrow();
            let spec = specs
                .iter()
                .find(|spec| spec.resume.as_deref() == Some(session))
                .expect("resumed");
            spec.env.clone()
        };
        assert_eq!(env("s-new"), accounts().env(&second), "the one picked");
        assert_eq!(env("s-old"), accounts().env(&first), "the one moved to");
        assert_eq!(spawned(&backend), 2, "no restart to switch accounts");
    }

    #[gpui_kit::test]
    fn each_tab_comes_back_in_its_permission_mode(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let layouts = dir.path().join("layouts.json");
        let first = Stored::default();
        let before = open_in(
            cx,
            first.clone(),
            Some(layouts.clone()),
            no_accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        pick(cx, before, "s-new");
        click(cx, before, "chat-mode");
        click(cx, before, "chat-mode-Auto");
        click(cx, before, "chat-split-right");
        pick(cx, before, "s-old");
        let inherited = |backend: &Stored| backend.0.borrow().last().and_then(|spec| spec.mode);
        assert_eq!(
            inherited(&first),
            Some(PermissionMode::Auto),
            "a new tab goes on in the mode last used"
        );
        // The new tab is the right-hand pane.
        for id in ["chat-mode", "chat-mode-Plan"] {
            cx.update_window(before, |_, window, cx| {
                window.within(("resizable-panel", 1_usize)).click(id, cx);
            })
            .expect("window");
            cx.run_until_parked();
        }

        let backend = Stored::default();
        open_in(
            cx,
            backend.clone(),
            Some(layouts),
            no_accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        let mode = |session: &str| {
            let specs = backend.0.borrow();
            let spec = specs
                .iter()
                .find(|spec| spec.resume.as_deref() == Some(session))
                .expect("resumed");
            spec.mode
        };
        assert_eq!(mode("s-new"), Some(PermissionMode::Auto), "the one picked");
        assert_eq!(mode("s-old"), Some(PermissionMode::Plan), "its own");
        let kept = std::fs::read_to_string(dir.path().join("layouts.json")).expect("kept");
        assert!(
            kept.contains(r#""after_plan""#),
            "Auto, once the plan is approved: {kept}"
        );
    }
    /// Whoever opens it: the user beside the chat, or the phone from it.
    #[gpui_kit::test]
    fn a_new_chat_goes_on_in_the_mode_and_effort_last_used(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let layouts = dir.path().join("layouts.json");
        let open = |cx: &mut TestAppContext, backend: &Stored| {
            open_in(
                cx,
                backend.clone(),
                Some(layouts.clone()),
                no_accounts(),
                Some(env!("CARGO_MANIFEST_DIR").into()),
            )
        };
        let before = open(cx, &Stored::default());
        click(cx, before, "chat-mode");
        click(cx, before, "chat-mode-Auto");
        let kept = std::fs::read_to_string(&layouts).expect("kept");
        let with_effort = kept.replace(r#""mode":"#, r#""effort":"max","mode":"#);
        assert_ne!(with_effort, kept, "the mode is kept");
        std::fs::write(&layouts, with_effort).expect("write the layout");

        let backend = Stored::default();
        let window = open(cx, &backend);
        let last = |count: usize| {
            let specs = backend.0.borrow();
            assert_eq!(specs.len(), count, "one more process");
            specs.last().map(|spec| (spec.mode, spec.effort))
        };
        let expected = Some((Some(PermissionMode::Auto), Some(Effort::Max)));
        assert_eq!(last(1), expected, "as it was left");
        click(cx, window, "chat-split-right");
        assert_eq!(last(2), expected);
        let hub = cx.update(|cx| vortex_workspace::remote_hub(cx));
        let from = hub.read_with(cx, |hub, _| hub.session_ids()).remove(0);
        let ask = vortex_remote::FromPhone::NewSession {
            from,
            harness: "claude".into(),
            account: String::new(),
        };
        hub.update(cx, |hub, cx| hub.handle(ask, cx));
        cx.run_until_parked();
        assert_eq!(last(3), expected);
    }
}
