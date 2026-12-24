//! How the conversation reads: long output cut to a few lines, what the
//! agent looked up folded into one line, lines kept at a readable length,
//! and cards that ask always showing their answers.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod reading {
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{TestAppContext, px, size};
    use serde_json::{Value, json};
    use vortex_agent::{AgentEvent, BlockKey, PermissionRequest, Remember, ToolCall, TurnOutcome};
    use vortex_chat::{ChatEvent, Reading, Status};

    use super::common::Harness;

    fn tool(harness: &Harness, cx: &mut TestAppContext, id: &str, name: &str, input: Value) {
        harness.emit(
            cx,
            AgentEvent::ToolCall(ToolCall {
                id: id.into(),
                parent: None,
                name: name.into(),
                input,
            }),
        );
    }

    fn done(harness: &Harness, cx: &mut TestAppContext, id: &str, output: &str, is_error: bool) {
        harness.emit(
            cx,
            AgentEvent::ToolResult {
                id: id.into(),
                output: output.into(),
                pictures: Vec::new(),
                is_error,
                patch: Vec::new(),
            },
        );
    }

    fn lines(count: usize) -> String {
        let lines: Vec<String> = (1..=count).map(|n| format!("line {n}")).collect();
        lines.join("\n")
    }

    fn selected(harness: &Harness, cx: &mut TestAppContext, entry: u64) -> String {
        harness.with_window(cx, |window, cx| {
            let bounds = window.find(("tool-output", entry)).bounds();
            let inset = gpui_kit::point(px(8.), px(4.));
            window.drag(bounds.origin + inset, bounds.bottom_right() - inset, cx);
            gpui_kit::base::TextSelection::selected_text(window, cx)
        })
    }

    #[gpui_kit::test]
    fn long_output_opens_and_a_failure_shows_its_end(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "test it");
        assert_eq!(harness.commands().len(), 1);
        assert_eq!(harness.status(cx), Status::Running);
        tool(&harness, cx, "a", "Bash", json!({ "command": "ls" }));
        done(&harness, cx, "a", &lines(60), false);
        let shown = selected(&harness, cx, 2);
        assert!(
            shown.starts_with("line 1\n") && shown.ends_with("line 8"),
            "{shown}"
        );
        assert!(harness.with_window(cx, |window, _| {
            !window.find_all_by_label("Show all 60 lines").is_empty()
        }));
        harness.with_window(cx, |window, cx| window.click(("user-more", 2_u64), cx));
        let height = harness.with_window(cx, |window, _| {
            window.find(("tool-output", 2_u64)).bounds().size.height
        });
        assert!(
            height > px(700.),
            "all of it, not in a box of its own: {height:?}"
        );

        tool(&harness, cx, "b", "Bash", json!({ "command": "test" }));
        done(&harness, cx, "b", &lines(60), true);
        let shown = selected(&harness, cx, 3);
        assert!(
            shown.starts_with("line 53\n") && shown.ends_with("line 60"),
            "{shown}"
        );
    }

    #[gpui_kit::test]
    fn an_edit_whose_lines_wrap_offers_the_rest(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        cx.simulate_window_resize(harness.window, size(px(300.), px(700.)));
        harness.type_and_send(cx, "edit it");
        let long = "if (!response.ok) throw new Error('The notes server did not answer');";
        let input = json!({
            "file_path": "/work/a.js",
            "old_string": format!("one\ntwo\n{long}"),
            "new_string": format!("one\ntwo\n{long} // again"),
        });
        tool(&harness, cx, "a", "Edit", input);
        done(&harness, cx, "a", "ok", false);
        let offered = harness.with_window(cx, |window, _| {
            window.try_find(("user-more", 2_u64)).is_some()
        });
        assert!(offered);
    }

    #[gpui_kit::test]
    fn what_the_agent_looked_up_folds_into_one_line(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "look");
        let row = |entry: u64, cx: &mut TestAppContext| {
            harness.with_window(cx, |window, _| window.try_find(("tool", entry)).is_some())
        };
        for (id, name) in [("a", "Read"), ("b", "Read"), ("c", "Grep")] {
            tool(&harness, cx, id, name, json!({ "file_path": "/work/a.js" }));
        }
        done(&harness, cx, "a", "1", false);
        done(&harness, cx, "b", "1", false);
        assert!(row(2, cx) && row(3, cx), "two are rows of their own");
        done(&harness, cx, "c", "1", false);
        assert!(!row(2, cx) && !row(3, cx) && !row(4, cx));
        let said = |cx: &mut TestAppContext, text: &str| {
            harness.with_window(cx, |window, _| !window.find_all_by_label(text).is_empty())
        };
        assert!(said(cx, "Read 2 files, made 1 search"));
        // One that fails stays in sight, as does an edit.
        tool(
            &harness,
            cx,
            "d",
            "Read",
            json!({ "file_path": "/work/b.js" }),
        );
        done(&harness, cx, "d", "no such file", true);
        assert!(row(5, cx));
        harness.with_window(cx, |window, cx| window.click(("lookups", 2_u64), cx));
        assert!(row(2, cx) && row(3, cx) && row(4, cx), "opened");
        harness.with_window(cx, |window, cx| window.click(("lookups", 2_u64), cx));
        assert!(!row(3, cx));
        cx.update(|cx| {
            harness.view.update(cx, |view, cx| {
                let reading = Reading {
                    group_lookups: false,
                    ..Reading::default()
                };
                view.set_reading(reading, cx);
            });
        });
        assert!(row(2, cx) && row(3, cx) && !said(cx, "Read 2 files, made 1 search"));
    }

    #[gpui_kit::test]
    fn lines_run_only_so_far_in_a_wide_chat(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        cx.simulate_window_resize(harness.window, size(px(1600.), px(700.)));
        harness.type_and_send(cx, "hello");
        let bubble = |cx: &mut TestAppContext| {
            harness.with_window(cx, |window, _| window.find("user-bubble-1").bounds())
        };
        let kept = bubble(cx);
        assert!(kept.size.width < px(900.), "{kept:?}");
        let middle = kept.center().x;
        assert!(
            (middle - px(800.)).abs() < px(2.),
            "in the middle: {kept:?}"
        );
        cx.update(|cx| {
            harness.view.update(cx, |view, cx| {
                let reading = Reading {
                    full_width: true,
                    ..Reading::default()
                };
                view.set_reading(reading, cx);
            });
        });
        assert!(bubble(cx).size.width > px(1500.));
    }

    fn asked(harness: &Harness, cx: &mut TestAppContext, tool: &str, input: Value, rule: &str) {
        harness.emit(
            cx,
            AgentEvent::PermissionRequest(PermissionRequest {
                subagent: None,
                id: "ask".into(),
                tool: tool.into(),
                input,
                description: None,
                remember: Some(Remember::Rules(vec![rule.to_owned()])),
                questions: Vec::new(),
            }),
        );
    }

    /// The last thing on the card, which nothing may push out of the chat.
    fn feedback_bottom(harness: &Harness, cx: &mut TestAppContext) -> gpui_kit::Pixels {
        harness.with_window(cx, |window, _| {
            window.find("permission-feedback").bounds().bottom()
        })
    }

    #[gpui_kit::test]
    fn a_card_keeps_its_answers_in_a_short_chat(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "edit it");
        let input = json!({
            "file_path": "/work/a.js",
            "old_string": "a",
            "new_string": lines(60),
        });
        asked(&harness, cx, "Edit", input, "Edit(/work/**)");
        for height in [700., 480., 380.] {
            cx.simulate_window_resize(harness.window, size(px(700.), px(height)));
            let bottom = feedback_bottom(&harness, cx);
            assert!(bottom <= px(height), "{bottom:?} at {height}");
        }
    }

    #[gpui_kit::test]
    fn a_long_rule_is_cut_until_opened(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "run it");
        let command = lines(150);
        let rule = format!("Bash({command})");
        asked(&harness, cx, "Bash", json!({ "command": command }), &rule);
        let exactly = "Don't ask again allows exactly this command.";
        let said = harness.with_window(cx, |window, _| {
            !window.find_all_by_label(exactly).is_empty()
        });
        assert!(said, "it is on the card already");
        assert!(feedback_bottom(&harness, cx) <= px(700.));

        harness.with_window(cx, |window, cx| window.press("1", cx));
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        harness.type_and_send(cx, "again");
        asked(&harness, cx, "Bash", json!({ "command": "ls" }), &rule);
        harness.with_window(cx, |window, cx| window.click("permission-rule-more", cx));
        assert!(feedback_bottom(&harness, cx) <= px(700.), "it scrolls");
    }

    #[gpui_kit::test]
    fn a_file_named_in_an_answer_opens_and_a_picture_shows(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        // Beside the conversation's folder's other files.
        let project = tempfile::tempdir().expect("a folder");
        let folder = project.path().file_name().expect("its name").display();
        for (name, held) in [("a.js", "1\n2\n3\n"), ("logo.png", "png")] {
            std::fs::write(project.path().join(name), held).expect("a file");
        }
        harness.type_and_send(cx, "what changed?");
        let text = format!("`{folder}/a.js:3`\n\n![new logo]({folder}/logo.png)");
        let block = BlockKey {
            message_id: "m1".into(),
            index: 0,
        };
        harness.emit(cx, AgentEvent::TextDelta { block, text });
        let opened = std::rc::Rc::new(std::cell::RefCell::new(None));
        let seen = opened.clone();
        let view = harness.view.clone();
        cx.update(|cx| {
            cx.subscribe(&view, move |_, event: &ChatEvent, _| {
                if let ChatEvent::OpenFile { path, line } = event
                    && path.ends_with("a.js")
                {
                    seen.replace(Some((path.clone(), *line)));
                }
            })
            .detach();
        });
        harness.with_window(cx, |window, cx| {
            // Under its name, which is under the file's.
            let picture = window.find("text-picture-2-0").bounds();
            for above in [24., 36., 48., 60., 72.] {
                let at = picture.origin + gpui_kit::point(px(16.), px(-above));
                window.drag(at, at, cx);
            }
        });
        let (path, line) = opened.take().expect("the file opens");
        assert_eq!(path, project.path().join("a.js"));
        assert_eq!(line, Some(2), "counted from 0");
        let rows = cx.update(|cx| harness.view.read(cx).remote_rows());
        assert_eq!(rows.last().map(|row| row.pictures.len()), Some(1));
        assert_eq!(harness.status(cx), Status::Running);
        assert_eq!(harness.commands().len(), 1);
    }
}
