//! A long conversation is compacted when it has sat idle until its prompt
//! cache is nearly out of time.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod idle_compact {
    use std::time::Duration;

    use gpui_kit::TestAppContext;
    use vortex_agent::{AgentEvent, PromptTokens, SessionCommand, TurnOutcome};
    use vortex_chat::Status;

    use super::common::Harness;

    fn turn(harness: &Harness, cx: &mut TestAppContext, cached: u64, kept_for: Duration) {
        harness.type_and_send(cx, "go on");
        let tokens = PromptTokens {
            cached,
            written: 1_000,
            uncached: 0,
            kept_for: Some(kept_for),
        };
        harness.emit(cx, AgentEvent::PromptTokens(tokens));
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
    }

    fn wait(cx: &mut TestAppContext, minutes: u64) {
        cx.executor().advance_clock(Duration::from_mins(minutes));
        cx.run_until_parked();
    }

    fn compactions(harness: &Harness) -> usize {
        let asked = |command: &SessionCommand| matches!(command, SessionCommand::Send(message) if message.text == "/compact");
        harness.commands().iter().filter(|it| asked(it)).count()
    }

    #[gpui_kit::test]
    fn a_long_idle_conversation_is_compacted_before_its_cache_expires(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        turn(&harness, cx, 250_000, Duration::from_hours(1));
        wait(cx, 50);
        assert_eq!(compactions(&harness), 0, "the cache has time left");
        wait(cx, 6);
        assert_eq!(compactions(&harness), 1);
        harness.emit(cx, AgentEvent::TurnEnded(TurnOutcome::Completed));
        wait(cx, 120);
        assert_eq!(compactions(&harness), 1, "once, not again and again");
    }

    #[gpui_kit::test]
    fn a_short_conversation_is_left_as_it_is(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        turn(&harness, cx, 50_000, Duration::from_hours(1));
        wait(cx, 120);
        assert_eq!(compactions(&harness), 0);
    }

    #[gpui_kit::test]
    fn a_cache_that_expires_in_minutes_is_not_waited_for(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        turn(&harness, cx, 250_000, Duration::from_mins(5));
        wait(cx, 120);
        assert_eq!(compactions(&harness), 0);
    }

    #[gpui_kit::test]
    fn none_is_sent_while_a_turn_runs(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        turn(&harness, cx, 250_000, Duration::from_hours(1));
        harness.type_and_send(cx, "one more");
        wait(cx, 120);
        assert_eq!(harness.status(cx), Status::Running);
        assert_eq!(compactions(&harness), 0);
    }
}
