//! The mode and effort the user chose hold until they choose another: over
//! what the agent falls back to, a new process, and another model.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod choices {
    use std::time::Duration;

    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt as _;
    use vortex_agent::{
        AgentEvent, Boosts, Effort, ModelOption, PermissionMode, SessionCommand, SessionInfo,
        TurnOutcome,
    };
    use vortex_chat::Status;

    use super::common::Harness;

    use PermissionMode::{AskBeforeEdits, Auto, EditAutomatically, Plan};

    fn ready(mode: PermissionMode) -> AgentEvent {
        let option = |id: &str, efforts: Vec<Effort>| ModelOption {
            fast: false,
            id: id.into(),
            resolved: id.into(),
            name: id.into(),
            description: String::new(),
            efforts,
        };
        AgentEvent::Ready(SessionInfo {
            models: vec![
                option("opus", vec![Effort::High, Effort::Xhigh, Effort::Max]),
                option("sonnet", vec![Effort::High, Effort::Xhigh, Effort::Max]),
                option("haiku", Vec::new()),
            ],
            mode,
            account: None,
            signed_out: false,
            commands: Vec::new(),
            ..SessionInfo::default()
        })
    }

    fn pick(harness: &Harness, cx: &mut TestAppContext, mode: PermissionMode) {
        cx.update(|cx| harness.view.update(cx, |chat, cx| chat.set_mode(mode, cx)));
        harness.emit(cx, AgentEvent::ModeChanged(mode));
    }

    /// What was asked of the agent since the last call, but for refreshes.
    fn asked(harness: &Harness) -> Vec<SessionCommand> {
        let changes = |command: &SessionCommand| {
            matches!(
                command,
                SessionCommand::SetMode(_) | SessionCommand::SetEffort(_) | SessionCommand::Send(_)
            )
        };
        harness.commands().into_iter().filter(changes).collect()
    }

    fn started_with(harness: &Harness) -> (Option<PermissionMode>, Option<Effort>) {
        let script = harness.script.borrow();
        let spec = script.last_spec.as_ref().expect("spawned");
        (spec.mode, spec.effort)
    }

    #[gpui_kit::test]
    fn auto_from_the_settings_is_restored_like_one_picked_here(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, ready(Auto));
        harness.emit(cx, AgentEvent::ModeChanged(AskBeforeEdits));
        assert_eq!(asked(&harness), [SessionCommand::SetMode(Auto)]);
        harness.type_and_send(cx, "not in this mode");
        assert_eq!(
            asked(&harness),
            [SessionCommand::SetMode(Auto)],
            "held back, and asked for once more"
        );
        assert_eq!(harness.status(cx), Status::Idle);
        harness.emit(cx, AgentEvent::ModeChanged(Auto));
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        assert_eq!(
            asked(&harness),
            [SessionCommand::Send("not in this mode".into())]
        );
    }

    #[gpui_kit::test]
    fn asking_before_edits_is_never_given_up_for_auto(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        cx.update(|cx| {
            harness
                .view
                .update(cx, |chat, cx| chat.set_mode(AskBeforeEdits, cx));
        });
        harness.emit(cx, ready(Auto));
        asked(&harness);
        harness.emit(cx, AgentEvent::ModeChanged(AskBeforeEdits));
        harness.type_and_send(cx, "go");
        assert_eq!(asked(&harness), [SessionCommand::Send("go".into())]);
    }

    /// The CLI goes back to the mode before a plan by itself, but only in
    /// the process that was in it.
    #[gpui_kit::test]
    fn a_plan_approved_after_the_chat_slept_goes_on_in_auto(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        let after = Duration::from_mins(30);
        cx.update(|cx| {
            harness
                .view
                .update(cx, |chat, cx| chat.set_sleep_after(Some(after), cx));
        });
        harness.emit(cx, ready(AskBeforeEdits));
        pick(&harness, cx, Auto);
        pick(&harness, cx, Plan);
        harness.type_and_send(cx, "plan it");
        harness.emit(
            cx,
            AgentEvent::Started {
                session_id: "s-1".into(),
                model: "opus".into(),
                cli_version: None,
            },
        );
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        cx.executor().advance_clock(after);
        cx.run_until_parked();
        assert!(cx.update(|cx| harness.view.read(cx).is_asleep()));

        harness.type_and_send(cx, "go on");
        assert_eq!(started_with(&harness).0, Some(Plan));
        harness.emit(cx, ready(Plan));
        asked(&harness);
        harness.emit(cx, AgentEvent::ModeChanged(AskBeforeEdits));
        assert_eq!(asked(&harness), [SessionCommand::SetMode(Auto)]);
        cx.update(|cx| assert_eq!(harness.view.read(cx).known_mode(), Some(Auto)));
    }

    #[gpui_kit::test]
    fn edit_automatically_is_restored_too(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, ready(AskBeforeEdits));
        pick(&harness, cx, EditAutomatically);
        asked(&harness);
        harness.emit(cx, AgentEvent::ModeChanged(Plan));
        assert_eq!(asked(&harness), []);
        harness.emit(cx, AgentEvent::ModeChanged(AskBeforeEdits));
        assert_eq!(
            asked(&harness),
            [SessionCommand::SetMode(EditAutomatically)]
        );
    }

    #[gpui_kit::test]
    fn the_effort_comes_back_after_another_model(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, ready(AskBeforeEdits));
        harness.emit(cx, AgentEvent::ModelChanged("opus".into()));
        harness.emit(cx, AgentEvent::EffortChanged(Some(Effort::High)));
        cx.update(|cx| {
            harness
                .view
                .update(cx, |chat, cx| chat.set_effort(Effort::Max, cx));
        });
        harness.emit(cx, AgentEvent::EffortChanged(Some(Effort::Max)));
        asked(&harness);
        harness.emit(cx, AgentEvent::ModelChanged("haiku".into()));
        harness.emit(cx, AgentEvent::EffortChanged(None));
        assert_eq!(asked(&harness), [], "it takes no effort");
        harness.emit(cx, AgentEvent::ModelChanged("sonnet".into()));
        harness.emit(cx, AgentEvent::EffortChanged(Some(Effort::High)));
        assert_eq!(asked(&harness), [SessionCommand::SetEffort(Effort::Max)]);
    }

    #[gpui_kit::test]
    fn leaving_ultracode_goes_back_to_the_effort_before_it(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, ready(AskBeforeEdits));
        harness.emit(cx, AgentEvent::ModelChanged("opus".into()));
        harness.emit(cx, AgentEvent::EffortChanged(Some(Effort::High)));
        let set = |cx: &mut TestAppContext, ultracode| {
            let boosts = Boosts {
                ultracode,
                ..Boosts::default()
            };
            harness.with_window(cx, |window, cx| {
                harness
                    .view
                    .update(cx, |chat, cx| chat.set_boosts(boosts, window, cx));
            });
        };
        set(cx, true);
        assert_eq!(started_with(&harness).1, Some(Effort::Xhigh));
        harness.emit(cx, ready(AskBeforeEdits));
        harness.emit(cx, AgentEvent::EffortChanged(Some(Effort::Xhigh)));
        set(cx, false);
        assert_eq!(started_with(&harness).1, Some(Effort::High));
    }
}
