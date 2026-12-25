//! What a paired phone may see of a chat and answer for it.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod remote {
    use gpui_kit::TestAppContext;
    use serde_json::json;
    use vortex_agent::{AgentEvent, Decision, PermissionRequest, Remember, SessionCommand};

    use vortex_chat::RemoteAnswer;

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

    /// The browser's question about a site reaches the phone as a request
    /// of its own, which a phone's allow never sends to the agent.
    #[gpui_kit::test]
    fn a_site_the_browser_asks_about_is_asked_of_the_phone(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let ask = |cx: &mut TestAppContext| harness.view.read_with(cx, |chat, _| chat.remote_ask());
        assert_eq!(ask(cx), None);
        let site = |cx: &mut TestAppContext, site: Option<&str>| {
            harness.view.update(cx, |chat, cx| {
                chat.set_site_ask(site.map(str::to_owned), cx);
            });
        };
        site(cx, Some("https://example.com"));
        let asked = ask(cx).expect("asked");
        assert_eq!(asked.request, "site:https://example.com");
        assert!(asked.title.ends_with("use https://example.com?"));
        assert!(harness.view.read_with(cx, |chat, _| chat.remote_asking()));
        assert!(
            harness
                .view
                .read_with(cx, |chat, _| chat.remote_asks_site(&asked.request))
        );
        site(cx, None);
        assert_eq!(ask(cx), None);
        assert!(!harness.view.read_with(cx, |chat, _| chat.remote_asking()));
    }

    fn deny(feedback: Option<&str>) -> SessionCommand {
        SessionCommand::Permission {
            request_id: "req-1".into(),
            decision: Decision::Deny {
                feedback: feedback.map(str::to_owned),
            },
        }
    }

    fn answer(harness: &Harness, cx: &mut TestAppContext, request: &str, answer: RemoteAnswer) {
        harness.with_window(cx, |window, cx| {
            harness.view.update(cx, |chat, cx| {
                chat.remote_answer(request, answer, window, cx);
            });
        });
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

        let (label, allows) = asked.lasting.expect("the card's own for this session");
        assert_eq!(label, "Allow for this session");
        assert!(allows.contains("starts with `touch`"), "{allows}");

        answer(&harness, cx, "req-0", RemoteAnswer::Once);
        assert_eq!(harness.commands(), [], "a request not asked is ignored");
        answer(&harness, cx, "req-1", RemoteAnswer::Once);
        assert_eq!(
            harness.commands(),
            [SessionCommand::Permission {
                request_id: "req-1".into(),
                decision: Decision::Allow,
            }],
            "once, never as a rule that lasts"
        );
        answer(&harness, cx, "req-1", RemoteAnswer::Once);
        assert_eq!(harness.commands(), [], "answered once");
        assert_eq!(ask(cx), None);
    }

    #[gpui_kit::test]
    fn a_phone_allows_edits_for_the_session_where_the_card_does(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        for (remember, decision) in [
            (
                Some(Remember::AcceptEdits),
                Decision::AllowAlways(vortex_agent::RuleScope::Session),
            ),
            (Some(Remember::ProjectRule), Decision::Allow),
        ] {
            harness.commands();
            let mut asked = permission();
            if let AgentEvent::PermissionRequest(request) = &mut asked {
                request.remember = remember;
            }
            harness.emit(cx, asked);
            answer(&harness, cx, "req-1", RemoteAnswer::Session);
            let request_id = "req-1".to_owned();
            let sent = SessionCommand::Permission {
                request_id,
                decision,
            };
            assert_eq!(harness.commands(), [sent], "a rule that lasts is not made");
        }
    }

    #[gpui_kit::test]
    fn a_phone_can_deny_and_cannot_allow_a_question(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        harness.commands();
        harness.emit(cx, permission());
        let why = RemoteAnswer::No(Some("use b.txt".into()));
        answer(&harness, cx, "req-1", why);
        assert_eq!(harness.commands(), [deny(Some("use b.txt"))]);

        let mut question = permission();
        if let AgentEvent::PermissionRequest(request) = &mut question {
            request.id = "req-2".into();
            request.tool = "AskUserQuestion".into();
            request.questions = vec![vortex_agent::Question {
                text: "Which?".into(),
                header: "Pick".into(),
                options: vec![vortex_agent::QuestionOption {
                    label: "Red".into(),
                    description: String::new(),
                }],
                multi_select: false,
            }];
        }
        harness.emit(cx, question);
        let ask = harness
            .view
            .read_with(cx, |chat, _| chat.remote_ask())
            .expect("a question");
        assert_eq!(ask.questions.len(), 1);
        assert_eq!(ask.questions[0].options[0].name, "Red");
        answer(&harness, cx, "req-2", RemoteAnswer::Once);
        assert_eq!(
            harness.commands(),
            [],
            "allowing a question answers it with nothing"
        );
    }

    /// A change of the chat's settings the phone asked for.
    type Change = dyn Fn(
        &mut vortex_chat::ChatView,
        &mut gpui_kit::Context<vortex_chat::ChatView>,
    ) -> Result<(), String>;

    fn question_request(id: &str, count: usize) -> AgentEvent {
        let mut request = permission();
        if let AgentEvent::PermissionRequest(it) = &mut request {
            it.id = id.into();
            it.tool = "AskUserQuestion".into();
            it.questions = (0..count)
                .map(|n| vortex_agent::Question {
                    text: format!("Q{n}?"),
                    header: format!("Q{n}"),
                    options: Vec::new(),
                    multi_select: n == 0,
                })
                .collect();
        }
        request
    }

    #[gpui_kit::test]
    fn questions_are_answered_in_order_and_a_wrong_count_is_refused(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "go");
        harness.commands();
        harness.emit(cx, question_request("q1", 2));
        let mut answer = |answers: &[&str], request: &str| {
            harness.with_window(cx, |window, cx| {
                let answers = answers.iter().map(|a| (*a).to_owned()).collect();
                harness.view.update(cx, |chat, cx| {
                    chat.remote_answer_questions(request, answers, window, cx)
                })
            })
        };
        assert!(
            answer(&["only one"], "q1").is_err(),
            "a count that does not match"
        );
        assert!(answer(&["a", " "], "q1").is_err(), "an empty answer");
        assert!(answer(&["a", "b"], "other").is_err(), "a request not asked");
        assert_eq!(harness.commands(), []);
        answer(&["Red, Blue", "yes"], "q1").unwrap();
        assert_eq!(
            harness.commands(),
            [SessionCommand::Permission {
                request_id: "q1".into(),
                decision: Decision::Answer(vec!["Red, Blue".into(), "yes".into()]),
            }]
        );
    }

    fn model(id: &str, efforts: Vec<vortex_agent::Effort>) -> vortex_agent::ModelOption {
        vortex_agent::ModelOption {
            fast: false,
            id: id.into(),
            resolved: id.into(),
            name: id.to_uppercase(),
            description: String::new(),
            efforts,
        }
    }

    #[gpui_kit::test]
    fn the_phone_changes_only_what_the_chat_offers(cx: &mut TestAppContext) {
        use vortex_agent::{Effort, PermissionMode};
        let harness = Harness::new(cx);
        harness.emit(
            cx,
            AgentEvent::ModelsChanged(vec![
                model("opus", vec![Effort::Low, Effort::High]),
                model("haiku", vec![]),
            ]),
        );
        harness.emit(cx, AgentEvent::ModelChanged("opus".into()));
        harness.emit(cx, AgentEvent::EffortChanged(Some(Effort::Low)));
        harness.commands();
        let controls = cx.update(|cx| harness.view.read(cx).remote_controls(cx));
        assert_eq!(controls.models.len(), 2);
        assert_eq!(controls.model, "opus");
        assert_eq!(controls.effort, "low");
        assert!(
            controls
                .modes
                .iter()
                .all(|mode| mode.id != "BypassPermissions")
        );

        let mut set = |change: &Change| harness.view.update(cx, |chat, cx| change(chat, cx));
        assert!(
            set(&|chat, cx| chat.remote_set_model("gpt", cx)).is_err(),
            "an unknown model"
        );
        assert!(
            set(&|chat, cx| chat.remote_set_effort("max", cx)).is_err(),
            "an effort the model lacks"
        );
        assert!(
            set(&|chat, cx| chat.remote_set_mode("BypassPermissions", cx)).is_err(),
            "bypass is never set from a phone"
        );
        assert!(set(&|chat, cx| chat.remote_set_mode("nonsense", cx)).is_err());
        assert_eq!(harness.commands(), [], "nothing refused reaches the agent");
        set(&|chat, cx| chat.remote_set_model("haiku", cx)).unwrap();
        set(&|chat, cx| chat.remote_set_effort("high", cx)).unwrap();
        set(&|chat, cx| chat.remote_set_mode("Plan", cx)).unwrap();
        let commands = harness.commands();
        assert!(commands.contains(&SessionCommand::SetModel("haiku".into())));
        assert!(commands.contains(&SessionCommand::SetEffort(Effort::High)));
        assert!(commands.contains(&SessionCommand::SetMode(PermissionMode::Plan)));
    }

    #[gpui_kit::test]
    fn stop_interrupts_only_a_running_turn_and_an_account_waits_for_it(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let stop = |cx: &mut TestAppContext| {
            harness.with_window(cx, |window, cx| {
                harness
                    .view
                    .update(cx, |chat, cx| chat.remote_stop(window, cx))
            })
        };
        assert!(stop(cx).is_err(), "nothing is running");
        harness.type_and_send(cx, "go");
        harness.commands();
        assert!(cx.update(|cx| harness.view.read(cx).remote_controls(cx).running));
        let moved = harness.with_window(cx, |window, cx| {
            harness.view.update(cx, |chat, cx| {
                chat.remote_set_account("", "someone", window, cx)
            })
        });
        assert!(
            moved.is_err(),
            "an account that is not added, and a turn that runs"
        );
        stop(cx).unwrap();
        assert_eq!(harness.commands(), [SessionCommand::Interrupt]);
    }

    #[gpui_kit::test]
    fn an_edit_is_asked_with_the_lines_it_changes(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let file = std::env::temp_dir().join("src").join("client.ts");
        let request = PermissionRequest {
            subagent: None,
            id: "req-1".into(),
            tool: "Edit".into(),
            input: json!({
                "file_path": file,
                "old_string": "let a = 1;\nlet b = 2;",
                "new_string": "let a = 3;",
            }),
            description: None,
            remember: None,
            questions: Vec::new(),
        };
        harness.emit(cx, AgentEvent::PermissionRequest(request));
        let asked = harness.view.read_with(cx, |chat, _| chat.remote_ask());
        let asked = asked.expect("asked");
        assert!(asked.edit);
        assert_eq!(
            asked.detail,
            "src/client.ts\n-let a = 1;\n-let b = 2;\n+let a = 3;"
        );
    }

    #[gpui_kit::test]
    fn a_waiting_message_shows_on_the_phone_and_can_be_dropped_there(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "first");
        harness.type_and_send(cx, "second");
        harness.type_and_send(cx, "third");
        let waiting = |cx: &mut TestAppContext| {
            let controls = harness
                .view
                .read_with(cx, vortex_chat::ChatView::remote_controls);
            let waiting = controls.waiting.into_iter();
            waiting.map(|one| (one.id, one.name)).collect::<Vec<_>>()
        };
        let shown = waiting(cx);
        let names: Vec<&str> = shown.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(names, ["second", "third"]);
        let drop = |cx: &mut TestAppContext, id: &str| {
            harness
                .view
                .update(cx, |chat, cx| chat.remote_unqueue(id, cx))
        };
        assert!(drop(cx, &shown[0].0).is_ok());
        assert_eq!(waiting(cx), [shown[1].clone()]);
        assert!(drop(cx, &shown[0].0).is_err(), "gone already");
    }
}
