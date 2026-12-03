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
            window.within("popup-menu").click(0usize, cx);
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
            window.within("popup-menu").click(0usize, cx);
        });
        cx.run_until_parked();
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("ok").is_none(), "nothing to confirm");
        });
        assert!(shown(&harness, cx, "first@example.com"));
    }
}
