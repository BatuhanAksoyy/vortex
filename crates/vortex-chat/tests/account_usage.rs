//! An added account's plan usage: asked apart from the chat's session, and
//! left alone for a while once Claude refuses to say it.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod account_support;
#[cfg(test)]
mod common;

#[cfg(test)]
mod account_usage {
    use std::time::{Duration, SystemTime};

    use gpui_kit::TestAppContext;
    use gpui_kit::test::{TestQueryExt, TestWindowExt};
    use vortex_agent::{AgentEvent, SessionCommand, SessionInfo, TurnOutcome, Usage, UsageWindow};

    use vortex_chat::Status;

    use super::account_support::{add, click, ready, shown};

    #[gpui_kit::test]
    fn an_added_account_is_asked_for_usage_apart_and_at_once(cx: &mut TestAppContext) {
        let harness = ready(cx);
        let session = Some(UsageWindow {
            percent: 12,
            resets_at: None,
        });
        harness.script.borrow_mut().usage = Some(Usage {
            session,
            ..Usage::default()
        });
        click(&harness, cx, "chat-account");
        add(&harness, cx, "second@example.com");
        harness.emit(cx, AgentEvent::Ready(SessionInfo::default()));
        // The session would answer with the last-signed-in account's numbers.
        let asked = harness.commands();
        assert!(!asked.contains(&SessionCommand::RefreshUsage), "{asked:?}");
        let asks = harness.script.borrow().usage_asks.clone();
        assert_eq!(asks.len(), 1);
        let config = asks[0].iter().any(|(var, _)| var == "CLAUDE_CONFIG_DIR");
        assert!(config, "a configuration of the account's own");
        assert!(harness.with_window(cx, |window, _| {
            window.try_find_by_label("5-hour limit 12%").is_some()
        }));

        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        assert_eq!(
            harness.script.borrow().usage_asks.len(),
            1,
            "it was answered just now"
        );
    }

    #[gpui_kit::test]
    fn the_panel_shows_another_account_s_usage_before_moving_to_it(cx: &mut TestAppContext) {
        let harness = ready(cx);
        click(&harness, cx, "chat-account");
        add(&harness, cx, "first@example.com");
        let second = add(&harness, cx, "second@example.com");
        harness.emit(cx, AgentEvent::Ready(SessionInfo::default()));
        let asked = harness.script.borrow().usage_asks.len();
        let lane = format!("chat-account-usage-{second}");
        let before = lane.clone();
        let label = harness.with_window(cx, move |window, _| {
            window.find(before).label().map(str::to_owned)
        });
        assert_eq!(label.as_deref(), Some("No usage reported yet"));
        harness.script.borrow_mut().usage = Some(Usage {
            session: Some(UsageWindow {
                percent: 64,
                resets_at: None,
            }),
            weekly: Some(UsageWindow {
                percent: 30,
                resets_at: Some(SystemTime::now() + Duration::from_hours(72)),
            }),
            ..Usage::default()
        });
        // Closed and opened again.
        click(&harness, cx, "chat-account");
        click(&harness, cx, "chat-account");
        assert_eq!(
            harness.script.borrow().usage_asks.len(),
            asked + 2,
            "the other account and the usual sign-in, asked apart"
        );
        harness.with_window(cx, move |window, _| {
            let found = window.find(lane.clone());
            assert!(found.visible(), "under its name");
            assert_eq!(
                found.label(),
                Some("5-hour limit 64% used, Weekly limit 30% used"),
                "both windows in one bar"
            );
            let row = window.within(lane);
            assert_eq!(row.find("5h").label(), Some("5h 64%"));
            let said = row.find("7d").label().map_or_default(str::to_owned);
            assert!(
                said.starts_with("7d 30% resets "),
                "with the reset that is known: {said}"
            );
        });
    }

    #[gpui_kit::test]
    fn the_usual_sign_in_is_an_account_with_usage_of_its_own(cx: &mut TestAppContext) {
        let harness = ready(cx);
        harness.emit(
            cx,
            AgentEvent::Usage(Usage {
                session: Some(UsageWindow {
                    percent: 40,
                    resets_at: None,
                }),
                ..Usage::default()
            }),
        );
        click(&harness, cx, "chat-account");
        add(&harness, cx, "second@example.com");
        harness.with_window(cx, |window, _| {
            let row = window.find("chat-account-usual-claude");
            assert!(row.visible(), "listed beside the added account");
            let said = window
                .find("chat-account-usage-usual-claude")
                .label()
                .map_or_default(str::to_owned);
            assert!(said.starts_with("5-hour limit 40%"), "{said}");
            assert_eq!(
                row.label(),
                Some("dev@example.com"),
                "named as it signed in"
            );
        });
    }

    #[gpui_kit::test]
    fn the_usual_sign_in_is_asked_apart_beside_an_added_account(cx: &mut TestAppContext) {
        let harness = ready(cx);
        harness.script.borrow_mut().usage = Some(Usage {
            session: Some(UsageWindow {
                percent: 55,
                resets_at: None,
            }),
            ..Usage::default()
        });
        click(&harness, cx, "chat-account");
        let added = add(&harness, cx, "second@example.com");
        click(&harness, cx, format!("chat-account-{added}"));
        harness.emit(cx, AgentEvent::Ready(SessionInfo::default()));
        let before = harness.script.borrow().usage_asks.len();
        // Closed and opened again.
        click(&harness, cx, "chat-account");
        click(&harness, cx, "chat-account");
        let asks = harness.script.borrow().usage_asks.clone();
        let usual: Vec<_> = asks[before..]
            .iter()
            .filter(|env| {
                env.iter()
                    .all(|(var, _)| var != "CLAUDE_SECURESTORAGE_CONFIG_DIR")
            })
            .collect();
        assert_eq!(usual.len(), 1, "the usual sign-in, asked apart: {asks:?}");
        harness.with_window(cx, |window, _| {
            let said = window
                .find("chat-account-usage-usual-claude")
                .label()
                .map_or_default(str::to_owned);
            assert!(said.starts_with("5-hour limit 55%"), "{said}");
        });
    }

    #[gpui_kit::test]
    fn an_explicit_choice_of_the_usual_sign_in_survives_turn_end(cx: &mut TestAppContext) {
        let harness = ready(cx);
        click(&harness, cx, "chat-account");
        add(&harness, cx, "second@example.com");
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        click(&harness, cx, "chat-account-usual-claude");
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        let account = harness
            .view
            .read_with(cx, |chat, _| chat.account().map(str::to_owned));
        assert_eq!(account, None, "keep the sign-in the user chose");
    }

    #[gpui_kit::test]
    fn a_refused_ask_says_so_and_is_not_repeated(cx: &mut TestAppContext) {
        let harness = ready(cx);
        click(&harness, cx, "chat-account");
        add(&harness, cx, "second@example.com");
        harness.emit(cx, AgentEvent::Ready(SessionInfo::default()));
        assert_eq!(harness.script.borrow().usage_asks.len(), 1);
        click(&harness, cx, "chat-usage");
        assert!(harness.with_window(cx, |window, _| window.find("chat-usage-refused").visible()));
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        cx.update(|cx| {
            harness
                .view
                .update(cx, vortex_chat::ChatView::refresh_usage);
        });
        let asks = harness.script.borrow().usage_asks.len();
        assert_eq!(asks, 1, "it waits before asking again");

        // A turn's own report still brings the numbers in.
        harness.type_and_send(cx, "hello");
        assert_eq!(harness.status(cx), Status::Running);
        let session = Some(UsageWindow {
            percent: 7,
            resets_at: None,
        });
        harness.emit(
            cx,
            AgentEvent::Usage(Usage {
                session,
                ..Usage::default()
            }),
        );
        assert!(shown(&harness, cx, "5-hour limit 7%"));
        let refused = harness.with_window(cx, |window, _| window.try_find("chat-usage-refused"));
        assert!(refused.is_none(), "the account answered");
    }
}
