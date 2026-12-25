//! The chat's customize mode: its items are moved and hidden, the usage
//! meter reads both windows, and the harness takes another color.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod customize {
    use std::{cell::RefCell, rc::Rc};

    use gpui_kit::test::{TestQueryExt, TestWindowExt};
    use gpui_kit::{TestAppContext, px, size};
    use serde_json::json;
    use vortex_agent::{
        Account, AgentEvent, ContextUsage, Effort, ModelOption, PermissionMode, PermissionRequest,
        SessionInfo, SpentTokens, ToolCall, Usage, UsageWindow,
    };
    use vortex_chat::{ChatEvent, ChatItem, ChatLook, UsageShown};

    use super::common::Harness;

    /// The looks the chat handed on to keep.
    fn kept(cx: &mut TestAppContext, harness: &Harness) -> Rc<RefCell<Vec<ChatLook>>> {
        let looks = Rc::new(RefCell::new(Vec::new()));
        let kept = looks.clone();
        let keep = move |_, event: &ChatEvent, _: &mut gpui_kit::App| {
            if let ChatEvent::LookChanged(look) = event {
                kept.borrow_mut().push(look.clone());
            }
        };
        cx.update(|cx| cx.subscribe(&harness.view, keep).detach());
        looks
    }

    fn current(cx: &mut TestAppContext) -> ChatLook {
        cx.update(|cx| ChatLook::current(cx).clone())
    }

    #[gpui_kit::test]
    fn items_move_from_the_title_bar_to_the_strip_and_hide(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let looks = kept(cx, &harness);
        harness.with_window(cx, |window, cx| window.click("chat-customize", cx));
        assert!(current(cx).editing);
        harness.with_window(cx, |window, _| {
            assert!(window.find("chat-look-bar").visible());
        });
        // Along the strip: a test drag jumps in eighths of the way, and a
        // first step over the transcript would never start it.
        harness.with_window(cx, |window, cx| {
            window.drag_to("chat-item-drag-agents", "chat-spot-bottom_start", cx);
        });
        let look = current(cx);
        assert!(!look.bottom_end.contains(&ChatItem::Agents));
        assert!(look.bottom_start.contains(&ChatItem::Agents));
        assert_eq!(looks.borrow().last(), Some(&look), "handed on to keep");

        // Without a drag, from the item's menu.
        harness.with_window(cx, |window, cx| window.click("chat-item-menu-account", cx));
        harness.with_window(cx, |window, cx| {
            let at = window
                .find_by_label("Move to Composer, right")
                .bounds()
                .center();
            window.drag(at, at, cx);
        });
        assert_eq!(current(cx).bottom_end.last(), Some(&ChatItem::Account));

        harness.with_window(cx, |window, cx| window.click("chat-item-menu-new_chat", cx));
        harness.with_window(cx, |window, cx| {
            let at = window.find_by_label("Hide").bounds().center();
            window.drag(at, at, cx);
        });
        assert_eq!(current(cx).hidden(), [ChatItem::NewChat]);
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("chat-new").is_none());
        });
        harness.with_window(cx, |window, cx| {
            window.drag_to("chat-look-chip-new_chat", "chat-spot-top", cx);
        });
        assert!(current(cx).top.contains(&ChatItem::NewChat), "shown again");

        harness.with_window(cx, |window, cx| window.click("chat-look-reset", cx));
        harness.with_window(cx, |window, cx| window.click("chat-customize", cx));
        let look = current(cx);
        assert_eq!(look, ChatLook::default());
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("chat-look-bar").is_none());
        });
    }

    #[gpui_kit::test]
    fn the_list_moves_items_between_its_rows(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.with_window(cx, |window, cx| window.click("chat-customize", cx));
        harness.with_window(cx, |window, cx| {
            window.drag_to("chat-look-chip-account", "chat-look-row-hidden", cx);
        });
        assert_eq!(current(cx).hidden(), [ChatItem::Account]);
        harness.with_window(cx, |window, cx| {
            window.drag_to("chat-look-chip-account", "chat-look-chip-context", cx);
        });
        let look = current(cx);
        let context = look
            .bottom_end
            .iter()
            .position(|item| *item == ChatItem::Context);
        let account = look
            .bottom_end
            .iter()
            .position(|item| *item == ChatItem::Account);
        assert_eq!(account.map(|at| at + 1), context, "put before it");
    }

    #[gpui_kit::test]
    fn the_meter_reads_both_windows_and_the_harness_takes_a_color(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let window = |percent| {
            Some(UsageWindow {
                percent,
                resets_at: None,
            })
        };
        harness.emit(
            cx,
            AgentEvent::Usage(Usage {
                session: window(12),
                weekly: window(40),
                ..Usage::default()
            }),
        );
        cx.update(|cx| {
            cx.set_global(ChatLook {
                usage: UsageShown::Both,
                ..ChatLook::default()
            });
        });
        harness.with_window(cx, |window, _| {
            assert!(
                window
                    .find_by_label("5-hour limit 12%, Weekly limit 40%")
                    .visible()
            );
        });

        harness.with_window(cx, |window, cx| window.click("chat-customize", cx));
        harness.with_window(cx, |window, cx| window.click("chat-look-color-red", cx));
        assert_eq!(current(cx).claude_color, Some(0xe5_48_4d));
        let red = cx.update(|cx| vortex_chat::Brand::Claude.color(cx));
        assert_eq!(red, gpui_kit::rgb(0xe5_48_4d).into());

        // The strip still sends while it is being customized.
        harness.commands();
        harness.type_and_send(cx, "hello");
        assert_eq!(harness.status(cx), vortex_chat::Status::Running);
        assert_ne!(harness.commands(), [] as [vortex_agent::SessionCommand; 0]);
    }

    const CONTROLS: [&str; 4] = ["chat-usage", "chat-new", "chat-customize", "chat-composer"];

    #[gpui_kit::test]
    fn the_header_keeps_its_buttons_in_a_narrow_chat(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        for width in [360., 280., 220.] {
            cx.simulate_window_resize(harness.window, size(px(width), px(700.)));
            harness.with_window(cx, |window, _| {
                for id in CONTROLS {
                    let right = window.find(id).bounds().right();
                    assert!(right <= px(width), "{id} reaches {right:?} in {width}");
                }
            });
        }
    }

    /// What the agent reports as it starts: a model that takes an effort and
    /// an account with a long address.
    fn ready() -> AgentEvent {
        let model = ModelOption {
            fast: false,
            id: "default".into(),
            resolved: "claude-opus-5-5".into(),
            name: "Default (recommended)".into(),
            description: String::new(),
            efforts: vec![Effort::Low, Effort::High],
        };
        AgentEvent::Ready(SessionInfo {
            models: vec![model],
            mode: PermissionMode::AskBeforeEdits,
            account: Some(Account {
                email: "someone.with.a.long.address@example-company.org".into(),
                organization: String::new(),
                plan: "Claude Max".into(),
            }),
            signed_out: false,
            commands: Vec::new(),
        })
    }

    /// The readings the meters show.
    fn readings() -> [AgentEvent; 4] {
        let window = |percent| {
            Some(UsageWindow {
                percent,
                resets_at: None,
            })
        };
        [
            AgentEvent::EffortChanged(Some(Effort::High)),
            AgentEvent::Usage(Usage {
                session: window(40),
                weekly: window(12),
                ..Usage::default()
            }),
            AgentEvent::ContextUsage(ContextUsage {
                used_tokens: 14_000,
                max_tokens: 200_000,
                percent: Some(7),
                categories: Vec::new(),
            }),
            AgentEvent::SpentTokens(SpentTokens {
                input: 1_200,
                cached: 30_000,
                written: 4_000,
                output: 2_500,
            }),
        ]
    }

    /// A chat with everything the title bar and the composer's strip can
    /// show, and a tool at work on a long path, so a narrow chat has the
    /// most to fit.
    fn crowded(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        harness.emit(cx, ready());
        for reading in readings() {
            harness.emit(cx, reading);
        }
        harness.type_and_send(
            cx,
            "Please read the long file named below and tell me what it does",
        );
        let path = "/work/some/deeply/nested/folder/with/a/very/long/path/name.rs";
        let call = ToolCall {
            id: "tool-1".into(),
            parent: None,
            name: "Read".into(),
            input: json!({ "file_path": path }),
        };
        harness.emit(cx, AgentEvent::ToolCall(call));
        harness
    }

    const PARTS: [&str; 14] = [
        "chat-account",
        "chat-agents",
        "chat-usage",
        "chat-new",
        "chat-customize",
        "chat-composer",
        "chat-attach",
        "chat-skills",
        "chat-mode",
        "chat-model",
        "chat-effort",
        "chat-tokens",
        "chat-context",
        "chat-stop",
    ];

    /// The narrowest a pane of the workspace is.
    const NARROWEST: f32 = 280.;

    #[gpui_kit::test]
    fn nothing_in_a_narrow_chat_overlaps_or_leaves_it(cx: &mut TestAppContext) {
        let harness = crowded(cx);
        for width in [900., 700., 520., 420., 360., 300., NARROWEST] {
            cx.simulate_window_resize(harness.window, size(px(width), px(700.)));
            harness.with_window(cx, |window, _| {
                let found: Vec<_> = PARTS
                    .iter()
                    .filter_map(|id| Some((*id, window.try_find(*id)?.bounds())))
                    .collect();
                let missing: Vec<_> = PARTS
                    .iter()
                    .filter(|id| found.iter().all(|(shown, _)| shown != *id))
                    .collect();
                assert!(missing.is_empty(), "{missing:?} not shown at {width}");
                for (id, bounds) in &found {
                    assert!(
                        bounds.right() <= px(width),
                        "{id} reaches {:?} at {width}",
                        bounds.right()
                    );
                }
                for (at, (a, one)) in found.iter().enumerate() {
                    for (b, other) in &found[at + 1..] {
                        assert!(
                            !one.intersects(other),
                            "{a} {one:?} overlaps {b} {other:?} at {width}"
                        );
                    }
                }
            });
        }
    }

    #[gpui_kit::test]
    fn a_narrow_strip_takes_two_lines_not_a_column(cx: &mut TestAppContext) {
        let harness = crowded(cx);
        for width in [460., 360., 300.] {
            cx.simulate_window_resize(harness.window, size(px(width), px(700.)));
            let top = |id: &'static str, cx: &mut TestAppContext| {
                harness.with_window(cx, |window, _| window.find(id).bounds().center().y)
            };
            let first = top("chat-attach", cx);
            for id in ["chat-skills", "chat-mode", "chat-model", "chat-effort"] {
                assert_eq!(top(id, cx), first, "{id} at {width}");
            }
            let second = top("chat-stop", cx);
            assert!(second > first);
            assert!((top("chat-tokens", cx) - second).abs() < px(4.), "{width}");
        }
    }

    #[gpui_kit::test]
    fn a_customized_right_strip_wraps_without_losing_send_or_controls(cx: &mut TestAppContext) {
        let harness = crowded(cx);
        cx.update(|cx| {
            let mut look = ChatLook::current(cx).clone();
            look.bottom_end.append(&mut look.bottom_start);
            look.bottom_end.append(&mut look.top);
            cx.set_global(look);
        });
        cx.simulate_window_resize(harness.window, size(px(NARROWEST), px(700.)));
        harness.with_window(cx, |window, _| {
            let stop = window.find("chat-stop").bounds();
            assert!(stop.right() <= px(NARROWEST));
            for id in PARTS.into_iter().filter(|id| *id != "chat-stop") {
                let control = window.find(id).bounds();
                assert!(control.right() <= px(NARROWEST), "{id} leaves the panel");
                assert!(!control.intersects(&stop), "{id} overlaps Stop");
            }
        });
    }

    #[gpui_kit::test]
    fn a_narrow_chat_drops_the_words_its_buttons_have_icons_for(cx: &mut TestAppContext) {
        let harness = crowded(cx);
        let width_of = |harness: &Harness, cx: &mut TestAppContext, id: &str| {
            harness.with_window(cx, |window, _| {
                window.find(id.to_owned()).bounds().size.width
            })
        };
        cx.simulate_window_resize(harness.window, size(px(900.), px(700.)));
        let wide_mode = width_of(&harness, cx, "chat-mode");
        cx.simulate_window_resize(harness.window, size(px(400.), px(700.)));
        let narrow_mode = width_of(&harness, cx, "chat-mode");
        assert!(narrow_mode < wide_mode, "{narrow_mode:?} < {wide_mode:?}");
    }

    #[gpui_kit::test]
    fn a_permission_prompt_fits_a_narrow_chat(cx: &mut TestAppContext) {
        let harness = crowded(cx);
        harness.emit(
            cx,
            AgentEvent::PermissionRequest(PermissionRequest {
                subagent: None,
                id: "req-1".into(),
                tool: "Bash".into(),
                input: json!({ "command": "cargo build --release --workspace --all-targets" }),
                description: None,
                remember: None,
                questions: Vec::new(),
            }),
        );
        let buttons = ["permission-yes", "permission-no", "permission-feedback"];
        for width in [900., 520., 360., NARROWEST] {
            cx.simulate_window_resize(harness.window, size(px(width), px(700.)));
            harness.with_window(cx, |window, _| {
                let found: Vec<_> = buttons
                    .iter()
                    .filter_map(|id| Some((*id, window.try_find(*id)?.bounds())))
                    .collect();
                assert!(!found.is_empty(), "the prompt shows at {width}");
                for (id, bounds) in &found {
                    assert!(bounds.right() <= px(width), "{id} leaves at {width}");
                }
                for (at, (a, one)) in found.iter().enumerate() {
                    for (b, other) in &found[at + 1..] {
                        assert!(!one.intersects(other), "{a} overlaps {b} at {width}");
                    }
                }
            });
        }
    }
}
