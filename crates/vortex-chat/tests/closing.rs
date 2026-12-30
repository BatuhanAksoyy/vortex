//! What a conversation keeps as its session closes or another is opened in
//! its tab: the message being written, that its turn had not ended, and what
//! the user agreed to for it alone.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod closing {
    use std::{path::Path, time::Duration};

    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt;
    use serde_json::json;
    use vortex_agent::{
        AgentEvent, BlockKey, PastMessage, PermissionMode, PermissionRequest, Remember,
        SessionCommand, ToolCall, TurnOutcome,
    };
    use vortex_chat::{ChatEvent, Status};

    use super::common::Harness;

    mod ending;

    fn said(text: &str) -> AgentEvent {
        AgentEvent::TextDelta {
            block: BlockKey {
                message_id: "m-1".into(),
                index: 0,
            },
            text: text.into(),
        }
    }

    fn write_call() -> ToolCall {
        ToolCall {
            id: "tool-1".into(),
            parent: None,
            name: "Write".into(),
            input: json!({ "file_path": "/work/queue.js", "content": "one\ntwo\n" }),
        }
    }

    /// A chat that can open conversations `s-1` and `s-2`.
    fn with_stored(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        let stored = ["s-1", "s-2"].map(|id| {
            let messages = vec![
                PastMessage::User("Add a queue".into()),
                PastMessage::Agent(AgentEvent::ToolCall(write_call())),
            ];
            (id.to_owned(), messages)
        });
        harness.script.borrow_mut().stored = stored.into();
        harness
    }

    fn open(harness: &Harness, cx: &mut TestAppContext, id: &str) {
        let view = harness.view.clone();
        harness.with_window(cx, |window, cx| {
            let stored = vortex_chat::Stored {
                agent: "claude",
                id,
                open_elsewhere: false,
            };
            view.update(cx, |view, cx| view.open_session(&stored, window, cx));
        });
        cx.run_until_parked();
    }

    fn write(harness: &Harness, cx: &mut TestAppContext, text: &str) {
        harness.with_window(cx, |window, cx| window.click("chat-composer", cx));
        harness.with_window(cx, |window, cx| window.input(text, cx));
    }

    #[gpui_kit::test]
    fn what_waits_for_a_limit_is_written_again_with_its_conversation(cx: &mut TestAppContext) {
        let harness = with_stored(cx);
        open(&harness, cx, "s-1");
        harness.emit(
            cx,
            AgentEvent::Usage(vortex_agent::Usage {
                limited: Some(vortex_agent::Limited {
                    until: Some(std::time::SystemTime::now() + Duration::from_hours(1)),
                }),
                ..vortex_agent::Usage::default()
            }),
        );
        write(&harness, cx, "then test it");
        harness.with_window(cx, |window, cx| window.click("chat-limit-wait", cx));
        assert_eq!(written(&harness, cx), "");
        open(&harness, cx, "s-2");
        assert_eq!(written(&harness, cx), "", "not in the other conversation");
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("waiting-messages").is_none());
        });
        open(&harness, cx, "s-1");
        assert_eq!(written(&harness, cx), "then test it");
    }

    /// The box's text, by way of the clipboard.
    fn written(harness: &Harness, cx: &mut TestAppContext) -> String {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
        harness.with_window(cx, |window, cx| window.click("chat-composer", cx));
        harness.with_window(cx, |window, cx| {
            window.press("secondary-a", cx);
            window.press("secondary-c", cx);
        });
        let item = cx.read_from_clipboard();
        item.and_then(|item| item.text()).unwrap_or_default()
    }

    #[gpui_kit::test]
    fn a_message_being_written_stays_with_its_conversation(cx: &mut TestAppContext) {
        let harness = with_stored(cx);
        open(&harness, cx, "s-1");
        write(&harness, cx, "for the first");
        open(&harness, cx, "s-2");
        assert_eq!(written(&harness, cx), "");
        write(&harness, cx, "for the second");
        open(&harness, cx, "s-1");
        assert_eq!(written(&harness, cx), "for the first");
        open(&harness, cx, "s-2");
        assert_eq!(written(&harness, cx), "for the second");
    }

    #[gpui_kit::test]
    fn one_written_before_there_is_a_conversation_comes_along(cx: &mut TestAppContext) {
        let harness = with_stored(cx);
        write(&harness, cx, "written first");
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        let key = cx.update(|cx| harness.view.read(cx).blank_draft().map(str::to_owned));
        assert!(key.is_some(), "kept with the tab");
        open(&harness, cx, "s-1");
        assert_eq!(written(&harness, cx), "written first");
        cx.update(|cx| assert_eq!(harness.view.read(cx).blank_draft(), None));
    }

    #[gpui_kit::test]
    fn starting_over_while_the_agent_works_is_asked_first(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let asked_for_tab = std::rc::Rc::new(std::cell::Cell::new(false));
        let seen = asked_for_tab.clone();
        cx.update(|cx| {
            cx.subscribe(&harness.view, move |_, event: &ChatEvent, _| {
                seen.set(seen.get() || *event == ChatEvent::NewTab);
            })
            .detach();
        });
        harness.type_and_send(cx, "a long job");
        harness.type_and_send(cx, "and then this");
        harness.with_window(cx, |window, cx| window.click("chat-new", cx));
        harness.with_window(cx, |window, cx| window.click("start-over-tab", cx));
        assert!(asked_for_tab.get());
        assert_eq!(harness.status(cx), Status::Running, "it goes on");

        harness.with_window(cx, |window, cx| window.click("chat-new", cx));
        harness.with_window(cx, |window, cx| window.click("start-over-stop", cx));
        assert_ne!(harness.status(cx), Status::Running);
        assert_eq!(written(&harness, cx), "and then this");
    }

    fn mode(harness: &Harness, cx: &mut TestAppContext) -> PermissionMode {
        cx.update(|cx| harness.view.read(cx).mode())
    }

    #[gpui_kit::test]
    fn what_was_agreed_to_for_a_conversation_ends_with_it(cx: &mut TestAppContext) {
        let harness = with_stored(cx);
        let view = harness.view.clone();
        cx.update(|cx| {
            view.update(cx, |view, cx| {
                view.set_mode(PermissionMode::BypassPermissions, cx);
            });
        });
        harness.emit(
            cx,
            AgentEvent::ModeChanged(PermissionMode::BypassPermissions),
        );
        open(&harness, cx, "s-1");
        assert_eq!(mode(&harness, cx), PermissionMode::AskBeforeEdits);

        harness.type_and_send(cx, "go on");
        let request = PermissionRequest {
            id: "perm-1".into(),
            tool: "Write".into(),
            input: write_call().input,
            subagent: None,
            description: None,
            remember: Some(Remember::AcceptEdits),
            questions: Vec::new(),
        };
        harness.emit(cx, AgentEvent::PermissionRequest(request));
        harness.with_window(cx, |window, cx| window.click("permission-always", cx));
        let all = PermissionMode::EditAutomatically;
        harness.emit(cx, AgentEvent::ModeChanged(all));
        assert_eq!(mode(&harness, cx), all, "for the rest of this one");
        cx.update(|cx| {
            let known = harness.view.read(cx).known_mode();
            assert_eq!(known, Some(PermissionMode::AskBeforeEdits), "for new ones");
        });
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        open(&harness, cx, "s-2");
        assert_eq!(mode(&harness, cx), PermissionMode::AskBeforeEdits);
    }

    fn keep_notes(harness: &Harness, cx: &mut TestAppContext, dir: &Path) {
        cx.update(|cx| {
            let dir = dir.to_owned();
            (harness.view).update(cx, |view, _| view.keep_notes_in(dir));
        });
    }

    #[gpui_kit::test]
    fn a_turn_the_session_was_closed_in_is_told_and_goes_on(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("a folder");
        let harness = with_stored(cx);
        keep_notes(&harness, cx, dir.path());
        open(&harness, cx, "s-1");
        harness.type_and_send(cx, "Add a queue");
        harness.emit(cx, said("Writing it"));
        harness.with_window(cx, |window, _| window.remove_window());
        drop(harness);
        cx.run_until_parked();

        let harness = with_stored(cx);
        keep_notes(&harness, cx, dir.path());
        open(&harness, cx, "s-1");
        harness.with_window(cx, |window, cx| {
            let notice = window.find(("notice", 3_u64));
            let said = notice.label().unwrap_or_default().to_owned();
            assert!(said.starts_with("Stopped at "), "{said}");
            window.click("notice-continue", cx);
        });
        let goes_on = harness.commands().pop();
        assert_eq!(
            goes_on,
            Some(SessionCommand::Send("Continue where you left off.".into()))
        );
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        open(&harness, cx, "s-2");
        open(&harness, cx, "s-1");
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("notice-continue").is_none(), "it ended");
        });
    }
}
