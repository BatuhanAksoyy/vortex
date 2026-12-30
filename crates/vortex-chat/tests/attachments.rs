//! Pictures and files sent with a message: pasted into the box, shown as
//! cards until sent, then shown in the transcript and sent to the agent.
//! Pictures a tool returns show under its row.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod attachments {
    use std::path::PathBuf;

    use gpui_kit::test::{TestQueryExt, TestWindowExt};
    use gpui_kit::{
        ClipboardEntry, ClipboardItem, ClipboardString, ExternalPaths, Image, ImageFormat,
        TestAppContext,
    };
    use serde_json::json;
    use vortex_agent::{AgentEvent, Message, Picture, SessionCommand, ToolCall};
    use vortex_chat::{PasteAsText, Status};

    use super::common::Harness;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

    fn paste(harness: &Harness, cx: &mut TestAppContext, entry: ClipboardEntry) {
        cx.write_to_clipboard(ClipboardItem {
            entries: vec![entry],
        });
        harness.with_window(cx, |window, cx| window.click("chat-composer", cx));
        harness.with_window(cx, |window, cx| window.press("secondary-v", cx));
    }

    #[gpui_kit::test]
    fn a_pasted_picture_is_sent_with_the_message(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let image = Image::from_bytes(ImageFormat::Png, PNG.to_vec());
        paste(&harness, cx, ClipboardEntry::Image(image));
        harness.with_window(cx, |window, _| {
            assert!(window.find("chat-attachment-0").visible());
        });

        harness.type_and_send(cx, "what is this?");
        let picture = Picture {
            media_type: "image/png".into(),
            data: PNG.into(),
        };
        let sent = Message {
            text: "what is this?".into(),
            pictures: vec![picture],
            files: Vec::new(),
            sent_at: None,
        };
        assert_eq!(harness.commands(), [SessionCommand::Send(sent)]);
        assert_eq!(harness.status(cx), Status::Running);
        harness.with_window(cx, |window, _| {
            assert!(
                window.try_find("chat-attachment-0").is_none(),
                "sent, so gone"
            );
            assert!(
                window.find_by_label("image/png").visible(),
                "shown in the message"
            );
        });
    }

    #[gpui_kit::test]
    fn text_with_a_picture_of_it_is_pasted_as_text(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let image = Image::from_bytes(ImageFormat::Png, PNG.to_vec());
        let cells = ClipboardString::new("one\ttwo".to_owned());
        cx.write_to_clipboard(ClipboardItem {
            entries: vec![ClipboardEntry::Image(image), ClipboardEntry::String(cells)],
        });
        harness.with_window(cx, |window, cx| window.click("chat-composer", cx));
        harness.with_window(cx, |window, cx| window.press("secondary-v", cx));
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        let sent = harness.commands();
        assert!(
            matches!(&*sent, [SessionCommand::Send(it)] if it.text == "one\ttwo" && it.pictures.is_empty()),
            "{sent:?}"
        );
    }

    #[gpui_kit::test]
    fn copied_files_go_by_name_and_need_no_text(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let file = PathBuf::from("/tmp/vortex-attach-test/notes.txt");
        let paths = ExternalPaths(vec![file.clone()].into());
        paste(&harness, cx, ClipboardEntry::ExternalPaths(paths));
        harness.with_window(cx, |window, cx| {
            assert!(window.find("chat-attachment-0").visible());
            window.press("enter", cx);
        });
        let sent = Message {
            text: String::new(),
            pictures: Vec::new(),
            files: vec![file],
            sent_at: None,
        };
        assert_eq!(harness.commands(), [SessionCommand::Send(sent)]);
    }

    #[gpui_kit::test]
    fn a_picture_a_tool_returned_shows_under_its_row(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "read the picture");
        harness.emit(
            cx,
            AgentEvent::ToolCall(ToolCall {
                id: "read".into(),
                parent: None,
                name: "Read".into(),
                input: json!({ "file_path": "shot.png" }),
            }),
        );
        harness.emit(
            cx,
            AgentEvent::ToolResult {
                id: "read".into(),
                output: String::new(),
                pictures: vec![Picture {
                    media_type: "image/png".into(),
                    data: PNG.into(),
                }],
                is_error: false,
                patch: Vec::new(),
            },
        );
        harness.with_window(cx, |window, _| {
            assert!(window.find_by_label("image/png").visible());
        });
    }

    #[gpui_kit::test]
    fn a_click_shows_a_picture_at_full_size_until_escape(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let image = Image::from_bytes(ImageFormat::Png, PNG.to_vec());
        paste(&harness, cx, ClipboardEntry::Image(image));
        harness.type_and_send(cx, "look");
        harness.with_window(cx, |window, cx| {
            window.click("user-picture-1-0", cx);
        });
        harness.with_window(cx, |window, cx| {
            let viewer = window.find("chat-picture-viewer").bounds();
            assert_eq!(viewer.size, window.viewport_size(), "the whole window");
            window.click("chat-picture", cx);
        });
        harness.with_window(cx, |window, cx| {
            assert!(
                window.find("chat-picture-viewer").visible(),
                "a click on the picture leaves it open"
            );
            window.press("escape", cx);
        });
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("chat-picture-viewer").is_none());
        });
        assert_eq!(
            harness.status(cx),
            Status::Running,
            "Escape closed only the picture"
        );
    }

    #[gpui_kit::test]
    fn removing_a_picture_does_not_show_it(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let image = Image::from_bytes(ImageFormat::Png, PNG.to_vec());
        paste(&harness, cx, ClipboardEntry::Image(image));
        harness.with_window(cx, |window, cx| window.hover("chat-attachment-0", cx));
        harness.with_window(cx, |window, cx| {
            let remove = window.find_by_label("Remove");
            let id = remove.path().last().cloned().expect("an id");
            window.click(id, cx);
        });
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("chat-attachment-0").is_none(), "removed");
            assert!(window.try_find("chat-picture-viewer").is_none());
        });
    }

    /// A chat that makes a card of a paste of more than 30 lines.
    fn folding(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        harness
            .view
            .update(cx, |chat, _| chat.set_longest_paste(Some(30)));
        harness
    }

    fn text(text: &str) -> ClipboardEntry {
        ClipboardEntry::String(ClipboardString::new(text.to_owned()))
    }

    fn sent(harness: &Harness, cx: &mut TestAppContext) -> String {
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        match harness.commands().pop() {
            Some(SessionCommand::Send(message)) => message.text,
            other => panic!("not a message: {other:?}"),
        }
    }

    #[gpui_kit::test]
    fn a_long_paste_is_a_card_that_opens_to_edit(cx: &mut TestAppContext) {
        let harness = folding(cx);
        paste(&harness, cx, text("short\n"));
        paste(&harness, cx, text(&"warning\n".repeat(31)));
        harness.with_window(cx, |window, cx| {
            let card = window.find("chat-attachment-0");
            assert_eq!(card.label(), Some("Pasted text, 31 lines"));
            window.click("chat-attachment-0", cx);
        });
        harness.with_window(cx, |window, cx| {
            window.press("secondary-a", cx);
            window.input("only this line", cx);
        });
        harness.with_window(cx, |window, cx| window.press("escape", cx));
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("chat-pasted").is_none());
            let card = window.find("chat-attachment-0");
            assert_eq!(card.label(), Some("Pasted text, 14 characters"));
        });
        assert_eq!(sent(&harness, cx), "short\n\nonly this line");
    }

    #[gpui_kit::test]
    fn a_card_goes_into_the_box_as_text(cx: &mut TestAppContext) {
        let log = "warning\n".repeat(31);
        for from_card in [false, true] {
            let harness = folding(cx);
            paste(&harness, cx, text(&log));
            harness.with_window(cx, |window, cx| {
                if from_card {
                    window.click("chat-attachment-0", cx);
                } else {
                    window.dispatch_action(Box::new(PasteAsText), cx);
                }
            });
            harness.with_window(cx, |window, cx| {
                if from_card {
                    window.click("chat-pasted-to-box", cx);
                }
            });
            harness.with_window(cx, |window, _| {
                assert!(window.try_find("chat-attachment-0").is_none());
            });
            assert_eq!(sent(&harness, cx), log.trim());
        }
    }
}
