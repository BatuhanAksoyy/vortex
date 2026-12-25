//! Removing an added account: from its row's menu, and what the chats that
//! ran with it do.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod account_support;
#[cfg(test)]
mod common;

#[cfg(test)]
mod account_removal {
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext as _, Entity, TestAppContext};
    use vortex_accounts::Accounts;
    use vortex_agent::{AgentEvent, SessionInfo, TurnOutcome};
    use vortex_chat::Status;

    use super::account_support::{account, add, click, ready, shown};
    use super::common::Harness;

    /// A chat whose accounts a test can also change, as another chat would.
    fn ready_shared(cx: &mut TestAppContext) -> (Harness, Entity<Accounts>) {
        let data = tempfile::tempdir().expect("temp dir");
        let accounts = cx
            .update(|cx| cx.new(|_| Accounts::load(data.path().to_owned()).expect("account list")));
        let harness = Harness::with_accounts(cx, None, accounts.clone(), data);
        harness.emit(
            cx,
            AgentEvent::Ready(SessionInfo {
                account: Some(account("dev@example.com", "Claude Pro")),
                ..SessionInfo::default()
            }),
        );
        harness.commands();
        (harness, accounts)
    }

    /// The environment the latest process was started with.
    fn last_env(harness: &Harness) -> Vec<(String, String)> {
        let script = harness.script.borrow();
        script.last_spec.as_ref().expect("spawned").env.clone()
    }

    fn store_of(env: &[(String, String)]) -> String {
        let (_, store) = env.first().cloned().expect("a credential store");
        store
    }

    #[gpui_kit::test]
    fn a_right_click_removes_an_added_account_and_its_sign_in(cx: &mut TestAppContext) {
        let (harness, accounts) = ready_shared(cx);
        click(&harness, cx, "chat-account");
        add(&harness, cx, "first@example.com");
        let id = add(&harness, cx, "second@example.com");
        harness.with_window(cx, move |window, cx| {
            window.right_click(format!("chat-account-menu-{id}"), cx);
        });
        cx.run_until_parked();
        harness.with_window(cx, |window, cx| {
            window.render_frame(cx);
            window.within("popup-menu").click(1usize, cx);
        });
        cx.run_until_parked();
        harness.with_window(cx, |window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("ok").is_some(), "asked first");
            window.click("ok", cx);
        });
        cx.run_until_parked();
        let kept: Vec<String> = cx.update(|cx| {
            let accounts = accounts.read(cx);
            accounts.added().iter().map(|a| a.email.clone()).collect()
        });
        assert_eq!(kept, ["first@example.com"]);
        assert!(shown(&harness, cx, "Removed second@example.com."));
    }

    #[gpui_kit::test]
    fn the_button_at_the_rows_end_opens_the_same_menu(cx: &mut TestAppContext) {
        let harness = ready(cx);
        click(&harness, cx, "chat-account");
        let first = add(&harness, cx, "first@example.com");
        let second = add(&harness, cx, "second@example.com");
        click(&harness, cx, format!("chat-account-more-{second}"));
        assert_eq!(
            account_of(&harness, cx),
            Some(first),
            "the row under it is not clicked"
        );
        harness.with_window(cx, |window, cx| {
            window.render_frame(cx);
            window.within("popup-menu").click(1usize, cx);
        });
        cx.run_until_parked();
        harness.with_window(cx, |window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("ok").is_some(), "asked first");
        });
    }

    #[gpui_kit::test]
    fn an_account_added_elsewhere_leaves_a_conversation_where_it_is(cx: &mut TestAppContext) {
        let (harness, accounts) = ready_shared(cx);
        let blank_data = tempfile::tempdir().expect("temp dir");
        let blank = Harness::with_accounts(cx, None, accounts, blank_data);
        harness.type_and_send(cx, "write the parser");
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        assert_eq!(account_of(&harness, cx), None);
        // Added from the blank one.
        click(&blank, cx, "chat-account");
        let added = add(&blank, cx, "work@example.com");
        assert_eq!(account_of(&blank, cx), Some(added));
        assert_eq!(account_of(&harness, cx), None, "it stays as it was held");
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        assert_eq!(account_of(&harness, cx), None);
    }

    fn account_of(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
        cx.update(|cx| harness.view.read(cx).account().map(str::to_owned))
    }

    /// Removes account `id` as another chat's panel would.
    fn remove(accounts: &Entity<Accounts>, cx: &mut TestAppContext, id: &str) {
        cx.update(|cx| {
            accounts.update(cx, |accounts, cx| {
                accounts.remove(id).expect("removed");
                cx.notify();
            });
        });
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_chat_of_a_removed_account_carries_on_with_another(cx: &mut TestAppContext) {
        let (harness, accounts) = ready_shared(cx);
        click(&harness, cx, "chat-account");
        let first = add(&harness, cx, "first@example.com");
        let second = add(&harness, cx, "second@example.com");
        assert!(store_of(&last_env(&harness)).ends_with(&first));
        remove(&accounts, cx, &first);
        assert!(store_of(&last_env(&harness)).ends_with(&second));
        assert_eq!(account_of(&harness, cx), Some(second));
    }

    #[gpui_kit::test]
    fn a_chat_of_the_last_removed_account_uses_the_usual_sign_in(cx: &mut TestAppContext) {
        let (harness, accounts) = ready_shared(cx);
        click(&harness, cx, "chat-account");
        let only = add(&harness, cx, "only@example.com");
        remove(&accounts, cx, &only);
        assert_eq!(last_env(&harness), Vec::new());
        assert_eq!(account_of(&harness, cx), None);
    }

    #[gpui_kit::test]
    fn a_running_turn_is_not_cut_off_by_a_removed_account(cx: &mut TestAppContext) {
        let (harness, accounts) = ready_shared(cx);
        click(&harness, cx, "chat-account");
        let first = add(&harness, cx, "first@example.com");
        let second = add(&harness, cx, "second@example.com");
        harness.type_and_send(cx, "write the parser");
        assert_eq!(harness.status(cx), Status::Running);
        let spawned = harness.script.borrow().spawned;
        remove(&accounts, cx, &first);
        assert_eq!(harness.script.borrow().spawned, spawned);
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        assert!(store_of(&last_env(&harness)).ends_with(&second));
    }

    #[gpui_kit::test]
    fn the_account_the_chat_runs_with_cannot_be_removed(cx: &mut TestAppContext) {
        let harness = ready(cx);
        click(&harness, cx, "chat-account");
        let id = add(&harness, cx, "first@example.com");
        harness.with_window(cx, move |window, cx| {
            window.right_click(format!("chat-account-menu-{id}"), cx);
        });
        cx.run_until_parked();
        harness.with_window(cx, |window, cx| {
            window.render_frame(cx);
            window.within("popup-menu").click(1usize, cx);
        });
        cx.run_until_parked();
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("ok").is_none(), "nothing to confirm");
        });
        assert!(shown(&harness, cx, "first@example.com"));
    }
}

/// A harness that keeps its own accounts, as `OpenCode` does: the panel offers
/// its providers and the sign-in runs in the browser.
#[cfg(test)]
mod provider_sign_in {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::{TestQueryExt, TestWindowExt};
    use vortex_agent::{Account, Provider};

    use super::common::Harness;

    fn provider(id: &str, name: &str, method: &str) -> Provider {
        Provider {
            id: id.into(),
            name: name.into(),
            method: method.into(),
        }
    }

    fn open_panel(cx: &mut TestAppContext, providers: Vec<Provider>) -> Harness {
        let harness = Harness::new(cx);
        harness.script.borrow_mut().own_accounts = Some(providers);
        harness.with_window(cx, |window, cx| window.click("chat-account", cx));
        cx.run_until_parked();
        harness
    }

    fn shown(harness: &Harness, cx: &mut TestAppContext, label: &str) -> bool {
        let label = label.to_owned();
        harness.with_window(cx, move |window, _| {
            !window.find_all_by_label(&label).is_empty()
        })
    }

    #[gpui_kit::test]
    fn a_browser_sign_in_reports_success(cx: &mut TestAppContext) {
        let account = provider("opencode", "OpenCode", "device");
        let harness = open_panel(cx, vec![account.clone()]);
        let connected = std::rc::Rc::new(std::cell::Cell::new(false));
        let seen = connected.clone();
        let _watch = cx.update(|cx| {
            cx.subscribe(
                &harness.view,
                move |_, event: &vortex_chat::ChatEvent, _| {
                    if matches!(event, vortex_chat::ChatEvent::ProviderSignedIn("opencode")) {
                        seen.set(true);
                    }
                },
            )
        });
        assert!(!shown(&harness, cx, "Reconnect OpenCode"));
        assert!(shown(&harness, cx, "Sign in with OpenCode"));
        harness.with_window(cx, |window, cx| {
            window.click("chat-provider-opencode-device", cx);
        });
        assert_eq!(harness.script.borrow().connected, Some(account));
        {
            let script = harness.script.borrow();
            let (page, done, _) = script.sign_in.as_ref().expect("a sign-in started");
            page.try_send("https://example.com/sign-in".into())
                .expect("page");
            done.try_send(Ok(Account::default())).expect("finish");
        }
        cx.run_until_parked();
        assert!(connected.get());
        assert!(shown(&harness, cx, "Signed in to OpenCode."));
    }

    #[gpui_kit::test]
    fn a_failed_sign_in_says_why(cx: &mut TestAppContext) {
        let harness = open_panel(cx, vec![provider("opencode", "OpenCode", "device")]);
        harness.with_window(cx, |window, cx| {
            window.click("chat-provider-opencode-device", cx);
        });
        {
            let script = harness.script.borrow();
            let (_, done, _) = script.sign_in.as_ref().expect("a sign-in started");
            done.try_send(Err(anyhow::anyhow!("asks for a code")))
                .expect("finish");
        }
        cx.run_until_parked();
        assert!(shown(&harness, cx, "The sign-in failed: asks for a code"));
    }
}

/// Another harness that keeps its own sign-in offers it in the accounts
/// panel of any chat.
#[cfg(test)]
mod own_sign_in {
    use std::{cell::RefCell, path::Path, rc::Rc};

    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt as _;
    use vortex_agent::{
        AgentBackend, PastMessage, PastSession, Pending, Session, SessionSpec, SignIn,
    };

    use super::common::{FakeBackend, Harness};

    /// The scripted backend under Antigravity's name: one that keeps its
    /// sign-in itself and gives it at a terminal command.
    struct Antigravity(FakeBackend);

    impl AgentBackend for Antigravity {
        fn name(&self) -> &'static str {
            "antigravity"
        }

        fn spawn(&self, spec: SessionSpec) -> anyhow::Result<Session> {
            self.0.spawn(spec)
        }

        fn past_sessions(&self, cwd: &Path) -> Pending<Vec<PastSession>> {
            self.0.past_sessions(cwd)
        }

        fn past_messages(&self, cwd: &Path, id: &str) -> Pending<Vec<PastMessage>> {
            self.0.past_messages(cwd, id)
        }

        fn sign_in(&self, env: Vec<(String, String)>) -> anyhow::Result<SignIn> {
            self.0.sign_in(env)
        }

        fn supports_accounts(&self) -> bool {
            false
        }

        fn sign_in_command(&self) -> Option<String> {
            Some("agy login".to_owned())
        }
    }

    #[gpui_kit::test]
    fn the_sign_in_of_another_harness_is_offered_from_any_chat(cx: &mut TestAppContext) {
        let other: Rc<dyn AgentBackend> = Rc::new(Antigravity(FakeBackend(Rc::default())));
        let harness = Harness::with(cx, Some(other));
        let asked = Rc::new(RefCell::new(Vec::new()));
        let seen = asked.clone();
        let _watch = cx.update(|cx| {
            cx.subscribe(
                &harness.view,
                move |_, event: &vortex_chat::ChatEvent, _| {
                    if let vortex_chat::ChatEvent::RunInTerminal {
                        agent: "antigravity",
                        command,
                    } = event
                    {
                        seen.borrow_mut().push(command.clone());
                    }
                },
            )
        });
        let click = |id: &'static str, cx: &mut TestAppContext| {
            harness.with_window(cx, |window, cx| window.click(id, cx));
        };
        click("chat-account", cx);
        click("chat-account-sign-in-antigravity", cx);
        assert_eq!(*asked.borrow(), ["agy login"]);
    }
}
