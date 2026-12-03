//! Once the last message the user sent scrolls out of view, it stays pinned
//! over the transcript, and hands over to the message's own box as that box
//! scrolls into view; the message before it slides in under it.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod pinned {
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{ScrollDelta, TestAppContext, point, px};
    use serde_json::json;
    use vortex_agent::{AgentEvent, ToolCall, TurnOutcome};

    use vortex_chat::Status;

    use super::common::Harness;

    fn pinned(harness: &Harness, cx: &mut TestAppContext) -> bool {
        harness.with_window(cx, |window, _| {
            window.try_find("chat-pinned-prompt").is_some()
        })
    }

    fn shows(harness: &Harness, cx: &mut TestAppContext, line: &str) -> bool {
        let label = format!("Your message: {line}");
        harness.with_window(cx, |window, _| !window.find_all_by_label(&label).is_empty())
    }

    /// Sends `text`, and the agent answers it with a long run of tool calls.
    fn long_turn(harness: &Harness, cx: &mut TestAppContext, text: &str) {
        harness.type_and_send(cx, text);
        for call in 0..80 {
            harness.emit(
                cx,
                AgentEvent::ToolCall(ToolCall {
                    id: format!("{text}-{call}"),
                    parent: None,
                    name: "Bash".into(),
                    input: json!({ "command": format!("echo {call}") }),
                }),
            );
        }
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
    }

    fn click_pinned(harness: &Harness, cx: &mut TestAppContext) {
        harness.with_window(cx, |window, cx| {
            window.click("chat-pinned-prompt", cx);
            window.render_frame(cx);
        });
    }

    #[gpui_kit::test]
    fn the_last_message_stays_pinned_once_it_scrolls_away(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        long_turn(&harness, cx, "Fix the build\nand the tests");
        assert_eq!(harness.status(cx), Status::Idle);
        assert!(
            !harness.commands().is_empty(),
            "the message went to the agent"
        );
        // The transcript follows its end, which leaves the message above.
        harness.with_window(cx, gpui_kit::test::TestWindowExt::render_frame);
        assert!(pinned(&harness, cx), "the message is out of view");
        assert!(shows(&harness, cx, "Fix the build"));
        click_pinned(&harness, cx);
        assert!(!pinned(&harness, cx), "back at the message");
    }

    /// Scrolls the transcript up by `by` pixels and draws the frame.
    fn scroll_up(harness: &Harness, cx: &mut TestAppContext, by: f32) {
        harness.with_window(cx, |window, cx| {
            window.render_frame(cx);
            let up = ScrollDelta::Pixels(point(px(0.), px(by)));
            window.scroll("chat-transcript-area", up, cx);
            window.render_frame(cx);
        });
    }

    /// Where the transcript starts, which its rows' places count from.
    fn area_top(window: &gpui_kit::Window) -> f32 {
        f32::from(window.find("chat-transcript-area").bounds().origin.y)
    }

    /// The top and height of the message box in view, if one is, the top
    /// from the transcript's top.
    fn box_bounds(harness: &Harness, cx: &mut TestAppContext) -> Option<(f32, f32)> {
        harness.with_window(cx, |window, _| {
            (1..200).find_map(|id| {
                let bounds = window.try_find(format!("user-bubble-{id}"))?.bounds();
                let top = f32::from(bounds.origin.y) - area_top(window);
                Some((top, f32::from(bounds.size.height)))
            })
        })
    }

    /// The top of the sent time above the box in view, from the transcript's top.
    fn sent_top(harness: &Harness, cx: &mut TestAppContext) -> Option<f32> {
        harness.with_window(cx, |window, _| {
            (1..200_u64).find_map(|id| {
                let bounds = window.try_find(("user-sent", id))?.bounds();
                Some(f32::from(bounds.origin.y) - area_top(window))
            })
        })
    }

    fn box_top(harness: &Harness, cx: &mut TestAppContext) -> Option<f32> {
        box_bounds(harness, cx).map(|(top, _)| top)
    }

    /// The pinned header's label and its top and bottom edges.
    fn header(harness: &Harness, cx: &mut TestAppContext) -> Option<(String, f32, f32)> {
        harness.with_window(cx, |window, _| {
            let found = window.try_find("chat-pinned-prompt")?;
            let bounds = found.bounds();
            let area = area_top(window);
            let (top, bottom) = (
                f32::from(bounds.origin.y) - area,
                f32::from(bounds.bottom()) - area,
            );
            Some((found.label()?.to_string(), top, bottom))
        })
    }

    /// Two long turns, scrolled up until the second message's box shows.
    fn at_second_box(harness: &Harness, cx: &mut TestAppContext) {
        long_turn(harness, cx, "Fix the build");
        long_turn(harness, cx, "Now the tests");
        harness.with_window(cx, gpui_kit::test::TestWindowExt::render_frame);
        while box_top(harness, cx).is_none() {
            scroll_up(harness, cx, 20.);
        }
    }

    #[gpui_kit::test]
    fn scrolling_up_past_a_message_pins_the_one_before(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        at_second_box(&harness, cx);
        // Scrolled well past the box, the message before it is pinned.
        for _ in 0..40 {
            scroll_up(&harness, cx, 20.);
        }
        assert!(
            shows(&harness, cx, "Fix the build"),
            "above the latest message, the one before it is pinned"
        );
        click_pinned(&harness, cx);
        assert!(!pinned(&harness, cx), "back at the first message");
    }

    const NOW: &str = "Your message: Now the tests";

    /// What holds of a header drawn while the second message's box is `shown`
    /// as its top and height.
    fn check_header(
        harness: &Harness,
        cx: &mut TestAppContext,
        (label, header_top, bottom): &(String, f32, f32),
        (top, height): (f32, f32),
    ) {
        if label == NOW {
            assert!(top < 0.5, "the box shows under its own header at {top}");
            assert!(
                (bottom - header_top - height).abs() < 0.5,
                "as tall as the box it hands over to: {} against {height}",
                bottom - header_top
            );
            assert!(
                header_top.abs() < 0.5,
                "pinned at the top, not at {header_top}"
            );
            return;
        }
        assert!(*bottom <= top + 0.5, "the one before stays above the box");
        if let Some(sent) = sent_top(harness, cx) {
            assert!(*bottom <= sent + 0.5, "and above the time it was sent at");
        }
    }

    #[gpui_kit::test]
    fn the_header_hands_over_to_the_messages_own_box(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        at_second_box(&harness, cx);
        let mut last: Option<(String, f32, f32)> = None;
        let mut handed_over = false;
        for _ in 0..400 {
            scroll_up(&harness, cx, 1.);
            let (shown, now) = (box_bounds(&harness, cx), header(&harness, cx));
            let Some((top, height)) = shown else { continue };
            match &now {
                Some(header) => check_header(&harness, cx, header, (top, height)),
                None if last.as_ref().is_some_and(|(label, ..)| label == NOW) => {
                    handed_over = true;
                    assert!(
                        (-0.5..1.5).contains(&top),
                        "the box takes its place at {top}"
                    );
                }
                None => {}
            }
            if let (Some((was, was_top, _)), Some((is, is_top, _))) = (&last, &now)
                && was == is
            {
                assert!(
                    (was_top - is_top).abs() <= 1.5,
                    "jumped from {was_top} to {is_top}"
                );
            }
            last = now;
        }
        assert!(handed_over, "the header gave way to the box");
        let (label, top, _) = last.expect("the message before is pinned in the end");
        assert_eq!(label, "Your message: Fix the build");
        assert!(top.abs() < 0.5, "and rests at the top, not {top}");
    }

    #[gpui_kit::test]
    fn the_first_message_hands_over_at_its_own_box_too(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        long_turn(&harness, cx, "Fix the build");
        long_turn(&harness, cx, "Now the tests");
        harness.with_window(cx, gpui_kit::test::TestWindowExt::render_frame);
        let first = |harness: &Harness, cx: &mut TestAppContext| {
            header(harness, cx).is_some_and(|(label, ..)| label == "Your message: Fix the build")
        };
        while !(first(&harness, cx) && box_top(&harness, cx).is_some()) {
            scroll_up(&harness, cx, 20.);
        }
        while first(&harness, cx) {
            scroll_up(&harness, cx, 1.);
        }
        let top = box_top(&harness, cx).expect("the first message's box shows");
        assert!(
            (-0.5..1.5).contains(&top),
            "the header gave way with the box at {top}"
        );
    }
}
