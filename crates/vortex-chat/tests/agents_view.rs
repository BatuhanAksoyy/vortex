//! The subagents view over or beside its chat: what it goes on showing, what
//! it says of one that waits for the user, and whose Escape is.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod agents_view {
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{Focusable as _, TestAppContext};
    use serde_json::json;
    use vortex_agent::{
        AgentEvent, Decision, PermissionRequest, SessionCommand, SubagentChange, SubagentEnd,
        SubagentEvent, ToolCall,
    };

    use vortex_chat::Status;

    use super::common::Harness;

    fn change(call: &str, change: SubagentChange) -> AgentEvent {
        let call = call.into();
        AgentEvent::Subagent(SubagentEvent { call, change })
    }

    fn end(call: &str) -> AgentEvent {
        let finished = SubagentChange::Finished {
            end: SubagentEnd::Failed,
            summary: "No such file.".into(),
            usage: None,
        };
        change(call, finished)
    }

    fn asks(call: &str) -> AgentEvent {
        AgentEvent::PermissionRequest(PermissionRequest {
            id: "ask".into(),
            tool: "Bash".into(),
            input: json!({ "command": "ls" }),
            description: None,
            remember: None,
            questions: Vec::new(),
            subagent: Some(call.into()),
        })
    }

    /// A turn whose subagents "one", card 2, and "two", card 3, run.
    fn two(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "start two");
        harness.commands();
        for name in ["one", "two"] {
            harness.emit(
                cx,
                AgentEvent::ToolCall(ToolCall {
                    id: name.into(),
                    parent: None,
                    name: "Agent".into(),
                    input: json!({}),
                }),
            );
            let started = SubagentChange::Started {
                description: name.into(),
                kind: None,
            };
            harness.emit(cx, change(name, started));
        }
        harness
    }

    fn click(harness: &Harness, cx: &mut TestAppContext, id: &'static str) {
        harness.with_window(cx, |window, cx| window.click(id, cx));
    }

    fn shown(harness: &Harness, cx: &mut TestAppContext, id: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find(id).is_some())
    }

    fn label(harness: &Harness, cx: &mut TestAppContext, id: &'static str) -> String {
        harness.with_window(cx, |window, _| {
            window.find(id).label().map_or_default(str::to_owned)
        })
    }

    #[gpui_kit::test]
    fn the_view_stays_on_the_subagent_it_opened_with(cx: &mut TestAppContext) {
        let harness = two(cx);
        click(&harness, cx, "chat-doing");
        assert_eq!(label(&harness, cx, "chat-agent-detail"), "two");
        harness.emit(cx, end("two"));
        assert_eq!(label(&harness, cx, "chat-agent-detail"), "two");
        assert_eq!(label(&harness, cx, "chat-agent-status"), "Failed");
        assert_eq!(label(&harness, cx, "chat-agents-summary"), "1 of 2 done");
        assert!(!shown(&harness, cx, "chat-agent-stop"), "it stops no other");
    }

    #[gpui_kit::test]
    fn one_that_waits_says_so_and_is_answered_under_the_view(cx: &mut TestAppContext) {
        let harness = two(cx);
        assert_eq!(label(&harness, cx, "chat-doing"), "2 subagents running");
        click(&harness, cx, "chat-agents");
        harness.emit(cx, asks("one"));
        assert_eq!(label(&harness, cx, "chat-agent-detail"), "two");
        harness.with_window(cx, |window, _| {
            let (one, two) = (window.find("chat-agent-2"), window.find("chat-agent-3"));
            assert!(one.bounds().top() < two.bounds().top(), "it comes first");
        });
        click(&harness, cx, "chat-agent-2");
        assert_eq!(
            label(&harness, cx, "chat-agent-status"),
            "Waiting for your permission: Bash"
        );
        harness.with_window(cx, |window, cx| window.press("1", cx));
        assert_eq!(harness.commands(), [], "the view has the keyboard");
        click(&harness, cx, "permission-title");
        harness.with_window(cx, |window, cx| window.press("1", cx));
        let allowed = SessionCommand::Permission {
            request_id: "ask".into(),
            decision: Decision::Allow,
        };
        assert_eq!(harness.commands(), [allowed]);
        assert!(shown(&harness, cx, "chat-agents-overlay"));
        harness.with_window(cx, |window, cx| window.press("escape", cx));
        assert!(!shown(&harness, cx, "chat-agents-overlay"));
        assert_eq!(harness.status(cx), Status::Running, "the turn goes on");
        assert_eq!(harness.commands(), []);
    }

    #[gpui_kit::test]
    fn a_chat_come_back_to_gives_its_open_view_the_keyboard(cx: &mut TestAppContext) {
        let harness = two(cx);
        click(&harness, cx, "chat-agents");
        harness.with_window(cx, |window, cx| {
            window.blur(cx);
            harness.view.focus_handle(cx).focus(window, cx);
        });
        harness.with_window(cx, |window, cx| window.press("escape", cx));
        assert!(!shown(&harness, cx, "chat-agents-dialog"));
        assert_eq!(harness.commands(), []);
        harness.with_window(cx, |window, cx| window.press("escape", cx));
        assert_eq!(harness.commands(), [SessionCommand::Interrupt]);
    }

    #[gpui_kit::test]
    fn beside_the_chat_the_view_leaves_it_to_be_written_in(cx: &mut TestAppContext) {
        let harness = two(cx);
        click(&harness, cx, "chat-agents");
        click(&harness, cx, "chat-agents-beside");
        harness.with_window(cx, |window, _| {
            let (chat, view) = (
                window.find("chat-composer"),
                window.find("chat-agents-dialog"),
            );
            assert!(chat.bounds().right() <= view.bounds().left());
            let (list, detail) = (
                window.find("chat-agents-list"),
                window.find("chat-agent-detail"),
            );
            assert!(list.bounds().bottom() <= detail.bounds().top());
        });
        click(&harness, cx, "chat-composer");
        harness.with_window(cx, |window, cx| window.input("and then", cx));
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        let waiting = harness.view.read_with(cx, |chat, _| {
            chat.waiting().map(|it| it.text.clone()).collect::<Vec<_>>()
        });
        assert_eq!(waiting, ["and then"]);
        harness.with_window(cx, |window, cx| window.press("escape", cx));
        assert_eq!(
            harness.commands(),
            [SessionCommand::Interrupt],
            "the chat's own"
        );
        click(&harness, cx, "chat-agents-beside");
        assert!(shown(&harness, cx, "chat-agents-overlay"));
        harness.with_window(cx, |window, cx| window.press("escape", cx));
        assert!(!shown(&harness, cx, "chat-agents-dialog"));
    }
}
