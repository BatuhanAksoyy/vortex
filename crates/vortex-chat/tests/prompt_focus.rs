//! Who has the keyboard when a permission or question card opens: a card
//! must not read what is being typed into the message box as its answer.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod prompt_focus {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::{TestQueryExt, TestWindowExt};
    use serde_json::json;
    use vortex_agent::{
        AgentEvent, Decision, PermissionMode, PermissionRequest, Question, QuestionOption,
        Remember, RuleScope, SessionCommand,
    };
    use vortex_chat::Status;

    use super::common::Harness;

    fn request(id: &str) -> PermissionRequest {
        PermissionRequest {
            subagent: None,
            id: id.into(),
            tool: "Bash".into(),
            input: json!({ "command": "touch a.txt" }),
            description: None,
            remember: Some(Remember::Rules(vec!["Bash(touch:*)".into()])),
            questions: Vec::new(),
        }
    }

    fn questions() -> PermissionRequest {
        let options = ["Red", "Blue"].map(|label| QuestionOption {
            label: label.into(),
            description: String::new(),
        });
        PermissionRequest {
            tool: "AskUserQuestion".into(),
            remember: None,
            questions: vec![Question {
                text: "Which color?".into(),
                header: "Color".into(),
                options: options.into(),
                multi_select: false,
            }],
            ..request("ask-1")
        }
    }

    fn allowed(id: &str) -> SessionCommand {
        SessionCommand::Permission {
            request_id: id.into(),
            decision: Decision::Allow,
        }
    }

    /// A chat mid-turn with `draft` typed into its box when `asked` comes.
    fn asked_while_typing(
        cx: &mut TestAppContext,
        draft: &str,
        asked: PermissionRequest,
    ) -> Harness {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "make a file");
        harness.commands();
        harness.with_window(cx, |window, cx| window.input(draft, cx));
        harness.emit(cx, AgentEvent::PermissionRequest(asked));
        harness
    }

    /// Sends what the box holds and says what it was, as the turn under way
    /// keeps the message waiting.
    fn send(harness: &Harness, cx: &mut TestAppContext) -> Vec<String> {
        press(harness, cx, "enter");
        cx.update(|cx| {
            let view = harness.view.read(cx);
            view.waiting().map(|m| m.text.clone()).collect()
        })
    }

    fn shown(harness: &Harness, cx: &mut TestAppContext, id: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find(id).is_some())
    }

    fn press(harness: &Harness, cx: &mut TestAppContext, key: &str) {
        harness.with_window(cx, |window, cx| window.press(key, cx));
    }

    fn click(harness: &Harness, cx: &mut TestAppContext, id: &'static str) {
        harness.with_window(cx, |window, cx| window.click(id, cx));
    }

    #[gpui_kit::test]
    fn keys_typed_into_a_draft_never_answer_a_permission(cx: &mut TestAppContext) {
        let harness = asked_while_typing(cx, "step ", request("req-1"));
        for key in ["1", "4", "a"] {
            press(&harness, cx, key);
        }
        assert_eq!(send(&harness, cx), ["step 14a"], "no letter is lost");
        assert_eq!(harness.commands(), [], "and nothing is approved");
        assert!(shown(&harness, cx, "permission-prompt"), "it still waits");
        assert_eq!(harness.status(cx), Status::Running);
    }

    #[gpui_kit::test]
    fn keys_typed_into_a_draft_never_answer_a_question(cx: &mut TestAppContext) {
        let harness = asked_while_typing(cx, "pick", questions());
        for key in ["space", "1"] {
            press(&harness, cx, key);
        }
        assert_eq!(send(&harness, cx), ["pick 1"]);
        assert_eq!(harness.commands(), []);
        assert!(shown(&harness, cx, "question-prompt"));
    }

    #[gpui_kit::test]
    fn a_card_opens_above_the_draft(cx: &mut TestAppContext) {
        let harness = asked_while_typing(cx, "half a thought", request("req-1"));
        harness.with_window(cx, |window, _| {
            let card = window.find("permission-prompt").bounds();
            let composer = window.find("chat-composer").bounds();
            assert!(card.bottom() <= composer.top());
        });
    }

    #[gpui_kit::test]
    fn a_click_gives_the_card_the_keys_and_an_answer_gives_them_back(cx: &mut TestAppContext) {
        let harness = asked_while_typing(cx, "wait", request("req-1"));
        harness.emit(cx, AgentEvent::PermissionRequest(request("req-2")));
        click(&harness, cx, "permission-title");
        press(&harness, cx, "1");
        assert_eq!(harness.commands(), [allowed("req-1")]);
        press(&harness, cx, "1");
        assert_eq!(harness.commands(), [allowed("req-2")], "answered in a row");
        press(&harness, cx, "1");
        assert_eq!(send(&harness, cx), ["wait1"], "the draft goes on");
        assert_eq!(harness.commands(), []);
    }

    #[gpui_kit::test]
    fn an_empty_box_makes_way_for_the_card(cx: &mut TestAppContext) {
        let harness = asked_while_typing(cx, "", request("req-1"));
        assert!(!shown(&harness, cx, "chat-composer"));
        press(&harness, cx, "1");
        assert_eq!(harness.commands(), [allowed("req-1")]);
        assert!(shown(&harness, cx, "chat-composer"));
    }

    #[gpui_kit::test]
    fn words_typed_at_a_card_start_a_message(cx: &mut TestAppContext) {
        for (asked, card) in [
            (request("req-1"), "permission-prompt"),
            (questions(), "question-prompt"),
        ] {
            let harness = asked_while_typing(cx, "", asked);
            for key in ["a", "l", "s", "o", "space", "1"] {
                press(&harness, cx, key);
            }
            assert_eq!(send(&harness, cx), ["also 1"], "the box took the words");
            assert_eq!(harness.commands(), [], "and Enter approved nothing");
            assert!(shown(&harness, cx, card), "the card still waits");
        }
    }

    fn asked_to(cx: &mut TestAppContext, tool: &str, input: serde_json::Value) -> Harness {
        let request = PermissionRequest {
            tool: tool.into(),
            input,
            remember: None,
            ..request("req-1")
        };
        asked_while_typing(cx, "", request)
    }

    #[gpui_kit::test]
    fn the_card_shows_the_lines_an_edit_changes(cx: &mut TestAppContext) {
        let edit = json!({
            "file_path": "/work/a.rs", "old_string": "one\ntwo", "new_string": "three"
        });
        let harness = asked_to(cx, "Edit", edit);
        harness.with_window(cx, |window, _| {
            let card = window.find("permission-prompt").bounds();
            let lines = window.find("permission-edit");
            assert_eq!(lines.label(), Some("Adds 1 line, removes 2 lines"));
            assert!(lines.bounds().bottom() <= card.bottom(), "inside the card");
        });
    }

    #[gpui_kit::test]
    fn the_plan_on_the_card_is_formatted(cx: &mut TestAppContext) {
        let plan = json!({ "plan": "# Add retries\n\nRun:\n\n```sh\nnpm test\n```\n" });
        let harness = asked_to(cx, "ExitPlanMode", plan);
        assert!(shown(&harness, cx, "permission-detail"));
        click(&harness, cx, "copy-code");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("npm test"));
    }

    #[gpui_kit::test]
    fn dont_ask_again_can_be_for_the_one_command(cx: &mut TestAppContext) {
        let harness = asked_while_typing(cx, "", request("req-1"));
        let says = |cx: &mut TestAppContext, words: &str| {
            harness.with_window(cx, |window, _| window.try_find_by_label(words).is_some())
        };
        let wide = "Don't ask again allows every command that starts with `touch`.";
        assert!(says(cx, wide));
        click(&harness, cx, "permission-rule-exact");
        assert!(says(cx, "Don't ask again allows exactly this command."));
        click(&harness, cx, "permission-always");
        let answer = SessionCommand::Permission {
            request_id: "req-1".into(),
            decision: Decision::AllowExactly(RuleScope::Project),
        };
        assert_eq!(harness.commands(), [answer]);
    }

    #[gpui_kit::test]
    fn an_agreed_plan_goes_on_in_the_mode_picked_with_it(cx: &mut TestAppContext) {
        let plan = PermissionRequest {
            tool: "ExitPlanMode".into(),
            input: json!({ "plan": "# Add retries" }),
            remember: None,
            ..request("p1")
        };
        for (option, mode) in [
            ("permission-plan-unasked", PermissionMode::EditAutomatically),
            ("permission-yes", PermissionMode::AskBeforeEdits),
        ] {
            let harness = asked_while_typing(cx, "", plan.clone());
            harness.emit(cx, AgentEvent::ModeChanged(PermissionMode::Plan));
            harness.commands();
            click(&harness, cx, option);
            assert_eq!(harness.commands(), [allowed("p1")]);
            // The agent leaves plan mode for the one it was in before.
            harness.emit(cx, AgentEvent::ModeChanged(PermissionMode::Auto));
            assert_eq!(harness.commands(), [SessionCommand::SetMode(mode)]);
        }
    }

    #[gpui_kit::test]
    fn the_working_row_says_it_waits_while_a_card_is_open(cx: &mut TestAppContext) {
        let harness = asked_while_typing(cx, "", request("req-1"));
        let doing = |cx: &mut TestAppContext| {
            cx.update(|cx| harness.view.read(cx).remote_controls(cx).working)
        };
        assert_eq!(doing(cx), "Waiting for your answer");
        press(&harness, cx, "1");
        assert_ne!(doing(cx), "Waiting for your answer");
    }
}
