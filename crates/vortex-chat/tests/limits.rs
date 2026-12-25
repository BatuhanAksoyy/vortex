//! A plan's limits as they fill up: what the usage panel says of them and
//! offers, and a message that waits for one to open.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod account_support;
#[cfg(test)]
mod codex;
#[cfg(test)]
mod common;

#[cfg(test)]
mod limits {
    use std::time::{Duration, SystemTime};

    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt;
    use vortex_agent::{
        AgentEvent, Limited, Message, SessionCommand, TurnOutcome, Usage, UsageWindow,
    };
    use vortex_chat::Status;

    use super::account_support::{add, ready, shown as said};
    use super::codex::{agent, click, offering_codex, shown};
    use super::common::Harness;

    const HOUR: Duration = Duration::from_hours(1);

    fn window(percent: u8, resets_in: Duration) -> UsageWindow {
        UsageWindow {
            percent,
            resets_at: Some(SystemTime::now() + resets_in),
        }
    }

    fn usage(session: UsageWindow, weekly: Option<UsageWindow>) -> AgentEvent {
        AgentEvent::Usage(Usage {
            session: Some(session),
            weekly,
            ..Usage::default()
        })
    }

    /// How long a reached limit lasts here: the clock is run past it, and
    /// each blink of the box's cursor on the way is a frame.
    const SOON: Duration = Duration::from_mins(1);

    fn reached() -> AgentEvent {
        AgentEvent::Usage(Usage {
            session: Some(window(100, SOON)),
            limited: Some(Limited {
                until: Some(SystemTime::now() + SOON),
            }),
            ..Usage::default()
        })
    }

    fn label(harness: &Harness, cx: &mut TestAppContext, id: &'static str) -> Option<String> {
        harness.with_window(cx, move |window, _| {
            let found = window.try_find(id)?;
            found.label().map(str::to_owned)
        })
    }

    fn sent(harness: &Harness) -> Vec<String> {
        let commands = harness.commands().into_iter();
        let sent = commands.filter_map(|command| match command {
            SessionCommand::Send(message) => Some(message.text),
            _ => None,
        });
        sent.collect()
    }

    /// Types `text` into the box without sending it.
    fn write(harness: &Harness, cx: &mut TestAppContext, text: &str) {
        click(harness, cx, "chat-composer");
        harness.with_window(cx, |window, cx| window.input(text, cx));
    }

    fn opens(cx: &mut TestAppContext) {
        cx.executor().advance_clock(SOON + Duration::from_secs(10));
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn the_panel_says_when_a_limit_resets_and_if_it_will_not_last(cx: &mut TestAppContext) {
        let harness = ready(cx);
        // Two of seven days gone.
        let five_days = 5 * 24 * HOUR;
        harness.emit(cx, usage(window(30, 2 * HOUR), Some(window(68, five_days))));
        click(&harness, cx, "chat-usage");
        let pace = label(&harness, cx, "chat-usage-pace").expect("ahead of an even use");
        assert!(
            pace.starts_with("At this pace it runs out around "),
            "{pace}"
        );
        assert!(label(&harness, cx, "chat-usage-resets").is_some());
        harness.emit(cx, usage(window(30, 2 * HOUR), Some(window(20, five_days))));
        assert_eq!(label(&harness, cx, "chat-usage-pace"), None, "it lasts");
    }

    #[gpui_kit::test]
    fn a_limit_nearly_used_up_offers_the_ways_on(cx: &mut TestAppContext) {
        let (harness, _codex) = offering_codex(cx);
        harness.emit(cx, usage(window(79, HOUR), None));
        click(&harness, cx, "chat-usage");
        assert_eq!(label(&harness, cx, "chat-usage-continue"), None);
        harness.emit(cx, usage(window(80, HOUR), None));
        assert!(said(&harness, cx, "Continue in Codex"));
        assert!(!shown(&harness, cx, "chat-usage-switch"), "one sign-in");
        click(&harness, cx, "chat-usage-continue");
        assert_eq!(agent(&harness, cx), "codex");
    }

    #[gpui_kit::test]
    fn with_other_accounts_the_panel_leads_to_them(cx: &mut TestAppContext) {
        let harness = ready(cx);
        click(&harness, cx, "chat-account");
        add(&harness, cx, "second@example.com");
        click(&harness, cx, "chat-account");
        harness.emit(cx, usage(window(90, HOUR), None));
        click(&harness, cx, "chat-usage");
        click(&harness, cx, "chat-usage-switch");
        assert!(!shown(&harness, cx, "chat-usage-panel"));
        assert!(shown(&harness, cx, "chat-account-panel"));
    }

    #[gpui_kit::test]
    fn a_harness_that_tells_no_limits_is_not_waited_for(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.script.borrow_mut().own_accounts = Some(Vec::new());
        click(&harness, cx, "chat-usage");
        assert!(said(&harness, cx, "OpenCode doesn't report plan limits."));
    }

    #[gpui_kit::test]
    fn a_message_waits_for_the_limit_and_is_sent_when_it_opens(cx: &mut TestAppContext) {
        let harness = ready(cx);
        harness.emit(cx, reached());
        let offer = |cx: &mut TestAppContext| shown(&harness, cx, "chat-limit-wait");
        assert!(!offer(cx), "nothing to send");
        write(&harness, cx, "write the parser");
        click(&harness, cx, "chat-limit-wait");
        assert_eq!(sent(&harness), Vec::<String>::new());
        assert!(!offer(cx), "the box is empty again");
        let until = label(&harness, cx, "waiting-until-0").expect("in view");
        assert!(until.starts_with("Sends at "), "{until}");
        assert_eq!(harness.status(cx), Status::Idle);
        opens(cx);
        assert_eq!(sent(&harness), ["write the parser"]);
        assert_eq!(harness.status(cx), Status::Running);
    }

    #[gpui_kit::test]
    fn a_turn_the_limit_cut_off_can_go_on_by_itself(cx: &mut TestAppContext) {
        let harness = ready(cx);
        harness.type_and_send(cx, "write the parser");
        harness.emit(cx, reached());
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        harness.commands();
        click(&harness, cx, "chat-limit-wait");
        opens(cx);
        assert_eq!(sent(&harness), ["Continue where you left off."]);
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        assert_eq!(sent(&harness), Vec::<String>::new(), "once");
    }

    #[gpui_kit::test]
    fn what_waits_can_be_taken_back_or_goes_on_another_account(cx: &mut TestAppContext) {
        let harness = ready(cx);
        click(&harness, cx, "chat-account");
        add(&harness, cx, "first@example.com");
        add(&harness, cx, "second@example.com");
        click(&harness, cx, "chat-account");
        harness.emit(cx, reached());
        write(&harness, cx, "one");
        click(&harness, cx, "chat-limit-wait");
        click(&harness, cx, "waiting-withdraw-0");
        assert!(!shown(&harness, cx, "waiting-messages"));
        click(&harness, cx, "chat-limit-wait");
        harness.commands();
        click(&harness, cx, "chat-limit-continue");
        assert_eq!(sent(&harness), ["one"], "no need to wait any more");
    }

    #[gpui_kit::test]
    fn a_phone_has_a_message_wait_too(cx: &mut TestAppContext) {
        let harness = ready(cx);
        let wait = |cx: &mut TestAppContext, text: &str| {
            let message = Message::from(text.to_owned());
            harness.with_window(cx, |window, cx| {
                harness.view.update(cx, |chat, cx| {
                    chat.remote_wait_for_limit(message, window, cx)
                })
            })
        };
        harness.emit(cx, reached());
        let controls = harness
            .view
            .read_with(cx, vortex_chat::ChatView::remote_controls);
        assert!(controls.limit_opens_at.is_some());
        assert!(wait(cx, "").is_err(), "nothing was cut off");
        assert_eq!(wait(cx, "hi"), Ok(()));
        let controls = harness
            .view
            .read_with(cx, vortex_chat::ChatView::remote_controls);
        assert_eq!(controls.waiting.len(), 1);
        assert!(controls.waiting[0].description.starts_with("Sends at "));
        opens(cx);
        assert_eq!(sent(&harness), ["hi"]);
    }
}
