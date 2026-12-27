//! Commands Vortex answers itself: they never reach the agent as a message,
//! and work while a turn is running.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod native {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt;
    use vortex_agent::{
        AgentEvent, ContextCategory, ContextKind, ContextUsage, ModelOption, PermissionMode,
        SessionCommand, SessionInfo, SlashCommand, Usage, UsageWindow,
    };
    use vortex_chat::Status;

    use super::common::Harness;

    fn ready() -> AgentEvent {
        let option = |id: &str, resolved: &str, name: &str| ModelOption {
            fast: false,
            id: id.into(),
            resolved: resolved.into(),
            name: name.into(),
            description: format!("{name} for tests"),
            efforts: Vec::new(),
        };
        let command = |name: &str| SlashCommand {
            name: name.into(),
            ..SlashCommand::default()
        };
        AgentEvent::Ready(SessionInfo {
            models: vec![
                option("default", "claude-opus-5-5", "Default (recommended)"),
                option("sonnet", "claude-sonnet-5-5", "Sonnet 5.5"),
                option("haiku", "claude-haiku-5-5", "Haiku 5.5"),
            ],
            mode: PermissionMode::AskBeforeEdits,
            account: None,
            signed_out: false,
            commands: vec![command("usage"), command("model"), command("compact")],
            ..SessionInfo::default()
        })
    }

    /// A chat whose agent is busy with a turn.
    fn busy(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        harness.emit(cx, ready());
        harness.emit(
            cx,
            AgentEvent::Usage(Usage {
                session: Some(UsageWindow {
                    percent: 40,
                    resets_at: None,
                }),
                ..Usage::default()
            }),
        );
        harness.emit(cx, AgentEvent::ContextUsage(context()));
        harness.type_and_send(cx, "work on it");
        assert_eq!(harness.status(cx), Status::Running);
        harness.commands();
        harness
    }

    fn context() -> ContextUsage {
        let category = |name: &str, tokens: u64, kind: ContextKind| ContextCategory {
            name: name.into(),
            tokens,
            kind,
        };
        ContextUsage {
            used_tokens: 14_000,
            max_tokens: 200_000,
            percent: Some(7),
            categories: vec![
                category("System prompt", 4_000, ContextKind::Used),
                category("Messages", 10_000, ContextKind::Used),
                category("System tools (deferred)", 19_000, ContextKind::Deferred),
                category("Free space", 186_000, ContextKind::Free),
            ],
        }
    }

    fn input(harness: &Harness, cx: &mut TestAppContext, text: &str) {
        harness.with_window(cx, |window, cx| window.input(text, cx));
    }

    fn press(harness: &Harness, cx: &mut TestAppContext, key: &str) {
        harness.with_window(cx, |window, cx| window.press(key, cx));
    }

    fn shown(harness: &Harness, cx: &mut TestAppContext, id: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find(id).is_some())
    }

    #[gpui_kit::test]
    fn usage_opens_its_panel_before_any_numbers_came(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, ready());
        harness.with_window(cx, |window, cx| window.click("chat-composer", cx));
        input(&harness, cx, "/usage");
        press(&harness, cx, "enter");
        assert!(shown(&harness, cx, "chat-usage-panel"));
        assert!(
            shown(&harness, cx, "chat-usage-empty"),
            "the panel says why it is empty"
        );
    }

    #[gpui_kit::test]
    fn usage_opens_its_panel_mid_turn_without_a_message(cx: &mut TestAppContext) {
        let harness = busy(cx);
        input(&harness, cx, "/usage");
        press(&harness, cx, "enter");
        assert_eq!(harness.commands(), [SessionCommand::RefreshUsage]);
        assert!(shown(&harness, cx, "chat-usage-panel"));
        assert_eq!(harness.status(cx), Status::Running);
        press(&harness, cx, "escape");
        assert!(!shown(&harness, cx, "chat-usage-panel"));
    }

    #[gpui_kit::test]
    fn an_alias_typed_past_the_menu_still_runs_natively(cx: &mut TestAppContext) {
        let harness = busy(cx);
        input(&harness, cx, "/cost");
        press(&harness, cx, "enter");
        assert_eq!(harness.commands(), [SessionCommand::RefreshUsage]);
    }

    #[gpui_kit::test]
    fn model_opens_a_picker_that_switches_on_enter(cx: &mut TestAppContext) {
        let harness = busy(cx);
        input(&harness, cx, "/model");
        press(&harness, cx, "enter");
        assert!(shown(&harness, cx, "chat-model-picker"));
        assert_eq!(
            harness.commands(),
            [SessionCommand::RefreshModels],
            "the list is asked for again"
        );
        press(&harness, cx, "down");
        press(&harness, cx, "enter");
        assert_eq!(
            harness.commands(),
            [SessionCommand::SetModel("sonnet".into())]
        );
        assert!(!shown(&harness, cx, "chat-model-picker"));
    }

    #[gpui_kit::test]
    fn typing_puts_the_picker_away(cx: &mut TestAppContext) {
        let harness = busy(cx);
        input(&harness, cx, "/model");
        press(&harness, cx, "enter");
        input(&harness, cx, "x");
        assert!(!shown(&harness, cx, "chat-model-picker"));
    }

    #[gpui_kit::test]
    fn a_named_model_switches_at_once(cx: &mut TestAppContext) {
        let harness = busy(cx);
        input(&harness, cx, "/model haiku");
        press(&harness, cx, "enter");
        assert_eq!(
            harness.commands(),
            [SessionCommand::SetModel("haiku".into())]
        );
    }

    #[gpui_kit::test]
    fn clear_starts_a_new_conversation_mid_turn(cx: &mut TestAppContext) {
        let harness = busy(cx);
        let spawned = harness.script.borrow().spawned;
        input(&harness, cx, "/clear");
        press(&harness, cx, "enter");
        assert_eq!(harness.script.borrow().spawned, spawned, "it asks");
        harness.with_window(cx, |window, cx| window.click("start-over-stop", cx));
        assert_eq!(harness.script.borrow().spawned, spawned + 1);
        assert_eq!(harness.status(cx), Status::Idle);
        assert!(shown(&harness, cx, "chat-empty"));
        assert!(
            harness.commands().is_empty(),
            "nothing reaches the new agent"
        );
    }

    #[gpui_kit::test]
    fn context_opens_its_breakdown_mid_turn(cx: &mut TestAppContext) {
        let harness = busy(cx);
        input(&harness, cx, "/context");
        press(&harness, cx, "enter");
        assert_eq!(harness.commands(), [SessionCommand::RefreshContext]);
        assert!(shown(&harness, cx, "chat-context-panel"));
        press(&harness, cx, "escape");
        assert!(!shown(&harness, cx, "chat-context-panel"));
        input(&harness, cx, "/usage");
        press(&harness, cx, "enter");
        assert!(
            shown(&harness, cx, "chat-usage-panel"),
            "focus went back to the composer"
        );
    }

    #[gpui_kit::test]
    fn the_context_meter_opens_the_breakdown(cx: &mut TestAppContext) {
        let harness = busy(cx);
        harness.with_window(cx, |window, cx| window.click("chat-context", cx));
        assert!(shown(&harness, cx, "chat-context-panel"));
        assert_eq!(harness.commands(), [SessionCommand::RefreshContext]);
        harness.with_window(cx, |window, cx| window.click("chat-usage", cx));
        assert!(shown(&harness, cx, "chat-usage-panel"));
        assert!(
            !shown(&harness, cx, "chat-context-panel"),
            "one panel at a time"
        );
    }

    /// Sends `text` as a phone does.
    fn from_phone(harness: &Harness, cx: &mut TestAppContext, text: &str) -> Result<bool, String> {
        harness.with_window(cx, |window, cx| {
            harness.view.update(cx, |chat, cx| {
                chat.remote_send(vortex_agent::Message::from(text.to_owned()), window, cx)
            })
        })
    }

    #[gpui_kit::test]
    fn a_phone_clear_starts_a_new_conversation_mid_turn(cx: &mut TestAppContext) {
        let harness = busy(cx);
        let spawned = harness.script.borrow().spawned;
        assert_eq!(from_phone(&harness, cx, "/Clear"), Ok(true));
        assert_eq!(harness.script.borrow().spawned, spawned + 1);
        assert_eq!(harness.status(cx), Status::Idle);
        assert!(harness.commands().is_empty(), "nothing reaches the agent");
    }

    #[gpui_kit::test]
    fn a_phone_names_a_model_in_any_case(cx: &mut TestAppContext) {
        let harness = busy(cx);
        assert_eq!(from_phone(&harness, cx, "/Model HAIKU"), Ok(true));
        assert_eq!(
            harness.commands(),
            [SessionCommand::SetModel("haiku".into())]
        );
        assert!(from_phone(&harness, cx, "/model nonesuch").is_err());
        assert_eq!(harness.commands(), [], "a model not offered is not sent");
    }

    #[gpui_kit::test]
    fn a_phone_is_told_where_a_desktop_panel_is(cx: &mut TestAppContext) {
        let harness = busy(cx);
        for text in ["/usage", "/Usage", "/context", "/model", "/hooks"] {
            assert!(from_phone(&harness, cx, text).is_err(), "{text}");
        }
        assert!(harness.commands().is_empty(), "nothing reaches the agent");
        assert!(!shown(&harness, cx, "chat-usage-panel"));
    }

    #[gpui_kit::test]
    fn a_command_a_phone_capitalised_reaches_the_agent_as_offered(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, ready());
        assert_eq!(from_phone(&harness, cx, "/Compact keep the plan"), Ok(true));
        let sent: Vec<String> = harness
            .commands()
            .into_iter()
            .filter_map(|command| match command {
                SessionCommand::Send(message) => Some(message.text),
                _ => None,
            })
            .collect();
        assert_eq!(sent, ["/compact keep the plan"]);
    }

    #[gpui_kit::test]
    fn a_phone_is_offered_the_agents_commands(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, ready());
        let names: Vec<String> = harness
            .view
            .read_with(cx, |chat, _| chat.remote_commands())
            .into_iter()
            .map(|command| command.name)
            .collect();
        assert_eq!(names, ["usage", "model", "compact"]);
    }
}
