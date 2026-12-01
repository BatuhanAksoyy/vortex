//! What a paired phone may see of a chat and answer for it.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod remote {
    use gpui_kit::TestAppContext;
    use serde_json::json;
    use vortex_agent::{AgentEvent, Decision, PermissionRequest, Remember, SessionCommand};

    use super::common::Harness;

    fn permission() -> AgentEvent {
        AgentEvent::PermissionRequest(PermissionRequest {
            subagent: None,
            id: "req-1".into(),
            tool: "Bash".into(),
            input: json!({ "command": "touch a.txt" }),
            description: None,
            remember: None,
            questions: Vec::new(),
        })
    }

    fn deny(feedback: Option<&str>) -> SessionCommand {
        SessionCommand::Permission {
            request_id: "req-1".into(),
            decision: Decision::Deny {
                feedback: feedback.map(str::to_owned),
            },
        }
    }

    /// What a phone may do: see the question and answer it once, only the
    /// one asked, only by allowing or denying.
    #[gpui_kit::test]
    fn a_phone_answers_the_pending_permission_once_and_never_for_good(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "make a file");
        assert_eq!(harness.status(cx), vortex_chat::Status::Running);
        harness.commands();
        let ask = |cx: &mut TestAppContext| harness.view.read_with(cx, |chat, _| chat.remote_ask());
        assert_eq!(ask(cx), None);
        let mut kept = permission();
        if let AgentEvent::PermissionRequest(request) = &mut kept {
            request.remember = Some(Remember::Rules(vec!["Bash(touch:*)".into()]));
        }
        harness.emit(cx, kept);
        let asked = ask(cx).expect("the request is shown");
        assert_eq!(asked.request, "req-1");
        assert!(asked.title.contains("run this command"), "{}", asked.title);
        assert_eq!(asked.detail, "touch a.txt");

        let answer = |cx: &mut TestAppContext, request: &'static str, allow: bool| {
            harness.with_window(cx, |window, cx| {
                harness.view.update(cx, |chat, cx| {
                    chat.remote_answer(request, allow, window, cx);
                });
            });
        };
        answer(cx, "req-0", true);
        assert_eq!(harness.commands(), [], "a request not asked is ignored");
        answer(cx, "req-1", true);
        assert_eq!(
            harness.commands(),
            [SessionCommand::Permission {
                request_id: "req-1".into(),
                decision: Decision::Allow,
            }],
            "once, never as a rule that lasts"
        );
        answer(cx, "req-1", true);
        assert_eq!(harness.commands(), [], "answered once");
        assert_eq!(ask(cx), None);
    }

    #[gpui_kit::test]
    fn a_phone_can_deny_and_cannot_answer_a_question(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        harness.commands();
        harness.emit(cx, permission());
        harness.with_window(cx, |window, cx| {
            harness.view.update(cx, |chat, cx| {
                chat.remote_answer("req-1", false, window, cx);
            });
        });
        assert_eq!(harness.commands(), [deny(None)]);

        let mut question = permission();
        if let AgentEvent::PermissionRequest(request) = &mut question {
            request.id = "req-2".into();
            request.tool = "AskUserQuestion".into();
            request.questions = vec![vortex_agent::Question {
                text: "Which?".into(),
                header: "Pick".into(),
                options: Vec::new(),
                multi_select: false,
            }];
        }
        harness.emit(cx, question);
        let ask = harness.view.read_with(cx, |chat, _| chat.remote_ask());
        assert_eq!(ask, None, "choices are made on the desktop");
        harness.with_window(cx, |window, cx| {
            harness
                .view
                .update(cx, |chat, cx| chat.remote_answer("req-2", true, window, cx));
        });
        assert_eq!(harness.commands(), []);
    }
}
