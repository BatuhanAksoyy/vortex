//! What the chat shows and offers as things go wrong: a server that does not
//! answer, a turn that failed, a sign-in that no longer holds, a warning.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod trouble {
    use std::time::{Duration, SystemTime};

    use gpui_kit::TestAppContext;
    use gpui_kit::test::{TestQueryExt, TestWindowExt};
    use serde_json::json;
    use vortex_agent::{
        Account, AgentEvent, Decision, Message, PermissionMode, PermissionRequest, Refusals,
        Remember, Retry, RetryCause, SessionCommand, SessionInfo, ToolCall, TurnOutcome,
    };
    use vortex_chat::Status;

    use super::common::Harness;

    fn shows(harness: &Harness, cx: &mut TestAppContext, label: &str) -> bool {
        harness.with_window(cx, |window, _| !window.find_all_by_label(label).is_empty())
    }

    fn offers(harness: &Harness, cx: &mut TestAppContext, id: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find(id).is_some())
    }

    fn click(harness: &Harness, cx: &mut TestAppContext, id: &'static str) {
        harness.with_window(cx, |window, cx| window.click(id, cx));
    }

    fn sent(harness: &Harness) -> Vec<Message> {
        let sent = harness.commands().into_iter();
        sent.filter_map(|command| match command {
            SessionCommand::Send(message) => Some(message),
            _ => None,
        })
        .collect()
    }

    fn fail(harness: &Harness, cx: &mut TestAppContext, why: &str) {
        let failed = TurnOutcome::Failed(why.into());
        harness.emit(cx, AgentEvent::TurnEnded(failed));
    }

    #[gpui_kit::test]
    fn a_failed_turn_is_sent_again(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "add a queue");
        assert_eq!(sent(&harness).len(), 1);
        fail(&harness, cx, "The server went away.");
        click(&harness, cx, "notice-try-again");
        assert_eq!(sent(&harness), ["add a queue".into()]);
        assert!(
            !offers(&harness, cx, "notice-try-again"),
            "while it runs again"
        );
    }

    #[gpui_kit::test]
    fn a_turn_that_got_somewhere_goes_on_from_there(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "add a queue");
        let call = ToolCall {
            id: "t1".into(),
            parent: None,
            name: "Bash".into(),
            input: json!({ "command": "ls" }),
        };
        harness.emit(cx, AgentEvent::ToolCall(call));
        harness.commands();
        fail(&harness, cx, "The server went away.");
        click(&harness, cx, "notice-try-again");
        assert_eq!(sent(&harness), ["Continue where you left off.".into()]);
    }

    #[gpui_kit::test]
    fn an_ended_session_is_started_again_to_try(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        let error = Some("it crashed".to_owned());
        harness.emit(cx, AgentEvent::Exited { error });
        click(&harness, cx, "notice-try-again");
        assert_eq!(harness.script.borrow().spawned, 2);
        assert_eq!(sent(&harness), ["go".into()]);
    }

    #[gpui_kit::test]
    fn no_sign_in_is_told_before_a_message_fails(cx: &mut TestAppContext) {
        let ready = |signed_out| {
            AgentEvent::Ready(SessionInfo {
                signed_out,
                ..SessionInfo::default()
            })
        };
        let harness = Harness::new(cx);
        assert!(!offers(&harness, cx, "chat-sign-in"));
        harness.emit(cx, ready(true));
        assert!(shows(&harness, cx, "You're not signed in to Claude Code."));
        click(&harness, cx, "chat-sign-in");
        let (_, done, _) = harness.script.borrow_mut().sign_in.take().expect("sign-in");
        done.try_send(Ok(Account {
            email: "me@example.com".into(),
            ..Account::default()
        }))
        .expect("finish the sign-in");
        cx.run_until_parked();
        let account = cx.update(|cx| harness.view.read(cx).account().map(str::to_owned));
        assert!(account.is_some(), "the chat goes on with it");
        assert_eq!(sent(&harness), [], "nothing was written yet");
        harness.emit(cx, ready(false));
        assert!(!offers(&harness, cx, "chat-sign-in"));
    }

    #[gpui_kit::test]
    fn a_message_too_long_goes_again_once_compacted(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        fail(&harness, cx, "Prompt is too long");
        sent(&harness);
        click(&harness, cx, "notice-compact");
        assert_eq!(sent(&harness), ["/compact".into()]);
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        assert_eq!(sent(&harness), ["go".into()]);
    }

    #[gpui_kit::test]
    fn a_lost_sign_in_is_made_from_the_failure_and_the_message_goes_again(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        fail(&harness, cx, "Not logged in · Please run /login");
        assert!(shows(&harness, cx, "You're not signed in to Claude Code."));
        click(&harness, cx, "notice-sign-in");
        let (_, done, _) = harness.script.borrow_mut().sign_in.take().expect("sign-in");
        done.try_send(Ok(Account {
            email: "me@example.com".into(),
            plan: "Max".into(),
            organization: String::new(),
        }))
        .expect("finish the sign-in");
        cx.run_until_parked();
        assert_eq!(sent(&harness), ["go".into()], "on the new account");
        let account = cx.update(|cx| harness.view.read(cx).account().map(str::to_owned));
        assert!(account.is_some());

        // Its sign-in lapses: signing in again keeps the account.
        fail(&harness, cx, "401 Unauthorized");
        click(&harness, cx, "notice-sign-in");
        let (_, done, env) = harness.script.borrow_mut().sign_in.take().expect("sign-in");
        assert!(!env.is_empty(), "in the account's own store");
        let spawned = harness.script.borrow().spawned;
        done.try_send(Ok(Account {
            email: "me@example.com".into(),
            plan: "Max".into(),
            organization: String::new(),
        }))
        .expect("finish the sign-in");
        cx.run_until_parked();
        assert_eq!(harness.script.borrow().spawned, spawned + 1);
        assert_eq!(sent(&harness), ["go".into()]);
        let now = cx.update(|cx| harness.view.read(cx).account().map(str::to_owned));
        assert_eq!(now, account);
    }

    #[gpui_kit::test]
    fn a_wait_for_the_server_says_why(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        harness.emit(
            cx,
            AgentEvent::Retrying(Retry {
                cause: RetryCause::Busy,
                attempt: 2,
                of: Some(10),
                at: Some(SystemTime::now() + Duration::from_millis(59_500)),
            }),
        );
        let waits = "The server is busy. Trying again in 60s (2 of 10)";
        assert!(shows(&harness, cx, waits));
        harness.emit(cx, AgentEvent::ThinkingTokens(5));
        assert!(!shows(&harness, cx, waits));
    }

    #[gpui_kit::test]
    fn a_warning_waits_for_the_first_message(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let warning = "Did not load: the MCP server linear";
        harness.emit(cx, AgentEvent::Warning(warning.into()));
        assert!(offers(&harness, cx, "chat-empty"), "an untouched chat");
        harness.type_and_send(cx, "go");
        assert!(shows(&harness, cx, warning));
        assert_eq!(harness.status(cx), Status::Running);
        harness.emit(cx, AgentEvent::Warning(warning.into()));
        let told = harness.with_window(cx, |window, _| window.find_all_by_label(warning).len());
        assert_eq!(told, 1, "once");
    }

    fn request(id: &str, tool: &str, input: serde_json::Value) -> PermissionRequest {
        PermissionRequest {
            id: id.into(),
            tool: tool.into(),
            input,
            description: None,
            remember: None,
            questions: Vec::new(),
            subagent: None,
        }
    }

    fn refuse(harness: &Harness, cx: &mut TestAppContext, words: &str) -> Vec<SessionCommand> {
        let asked = request("r1", "Bash", json!({ "command": "rm -rf dist" }));
        harness.emit(cx, AgentEvent::PermissionRequest(asked));
        harness.commands();
        click(harness, cx, "permission-feedback");
        harness.with_window(cx, |window, cx| window.input(words, cx));
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        harness.commands()
    }

    #[gpui_kit::test]
    fn words_with_a_refusal_reach_an_agent_that_hears_only_no(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.script.borrow_mut().refusals = Some(Refusals::Steered);
        harness.type_and_send(cx, "clean up");
        let commands = refuse(&harness, cx, "use trash instead");
        assert!(matches!(
            &commands[..],
            [
                SessionCommand::Permission {
                    decision: Decision::Deny { .. },
                    ..
                },
                SessionCommand::Steer(words),
            ] if words.text == "use trash instead"
        ));
    }

    #[gpui_kit::test]
    fn words_with_a_refusal_that_ends_the_turn_start_the_next(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.script.borrow_mut().refusals = Some(Refusals::EndTurn);
        harness.type_and_send(cx, "clean up");
        refuse(&harness, cx, "use trash instead");
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Interrupted));
        assert_eq!(sent(&harness), ["use trash instead".into()]);
        assert!(shows(&harness, cx, "Stopped because you said no"));
    }

    #[gpui_kit::test]
    fn a_card_of_several_changes_shows_each(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        let changes = json!({ "changes": [
            { "tool": "Delete", "file_path": "notes.md", "content": "a\nb" },
            { "tool": "Edit", "file_path": "store.js", "patch": "@@ -1 +1 @@\n-a\n+b\n" },
            { "tool": "Write", "file_path": "queue.js", "content": "x", "new_file": true },
        ] });
        let asked = request("r1", "Edit", changes);
        harness.emit(cx, AgentEvent::PermissionRequest(asked));
        for change in [
            "Delete notes.md · Deletes 2 lines",
            "Edit store.js · Adds 1 line, removes 1 line",
            "Create queue.js · Writes 1 line",
        ] {
            assert!(shows(&harness, cx, change), "{change}");
        }
        let ask = cx
            .update(|cx| harness.view.read(cx).remote_ask())
            .expect("asked");
        assert_eq!(ask.title, "Make these 3 changes?");
        assert!(
            ask.detail.contains("Delete notes.md\n-a\n-b"),
            "{}",
            ask.detail
        );
    }

    #[gpui_kit::test]
    fn a_rule_says_what_it_allows(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        let mut asked = request("r1", "Bash", json!({ "command": "npm test" }));
        asked.remember = Some(Remember::RulesEverywhere(vec!["Bash(npm test:*)".into()]));
        harness.emit(cx, AgentEvent::PermissionRequest(asked));
        let says = "Don't ask again allows every command that starts with `npm test`.";
        assert!(shows(&harness, cx, says));
        assert!(
            !offers(&harness, cx, "permission-always"),
            "no project rule"
        );
        assert!(offers(&harness, cx, "permission-everywhere"));
    }

    #[gpui_kit::test]
    fn a_running_command_shows_what_it_printed_last(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        let call = ToolCall {
            id: "t1".into(),
            parent: None,
            name: "Bash".into(),
            input: json!({ "command": "npm run e2e" }),
        };
        harness.emit(cx, AgentEvent::ToolCall(call));
        let text = "test passed\n".repeat(8);
        let id = "t1".into();
        harness.emit(cx, AgentEvent::ToolOutput { id, text });
        let height = |cx: &mut TestAppContext| {
            harness.with_window(cx, |window, _| {
                window.find(("tool-output", 2_u64)).bounds().size.height
            })
        };
        let last = height(cx);
        harness.with_window(cx, |window, cx| window.click(("tool", 2_u64), cx));
        assert!(height(cx) > last, "opened, it shows all eight lines");
    }

    #[gpui_kit::test]
    fn an_agreed_plan_starts_the_next_turn(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "plan it");
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        let plan = request("p1", "ExitPlanMode", json!({ "plan": "# Plan" }));
        harness.emit(cx, AgentEvent::PermissionRequest(plan));
        harness.commands();
        click(&harness, cx, "permission-yes");
        assert_eq!(harness.status(cx), Status::Running);
        let agreed = SessionCommand::Permission {
            request_id: "p1".into(),
            decision: Decision::Allow,
        };
        let mode = SessionCommand::SetMode(PermissionMode::AskBeforeEdits);
        assert_eq!(harness.commands(), [mode, agreed], "the turn starts in it");
    }
}
