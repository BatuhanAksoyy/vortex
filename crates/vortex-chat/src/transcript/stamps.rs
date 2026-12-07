//! When the agent's texts began.

use std::time::{Duration, SystemTime};

use vortex_agent::{AgentEvent, BlockKey, PastMessage};

use super::{Entry, Transcript};

fn text(message: &str) -> AgentEvent {
    AgentEvent::TextDelta {
        block: BlockKey {
            message_id: message.into(),
            index: 0,
        },
        text: "Hi".into(),
    }
}

fn time_of(transcript: &Transcript, index: usize) -> Option<SystemTime> {
    match transcript.entry(index) {
        Some((_, Entry::Text { at, .. })) => *at,
        other => panic!("not a text: {other:?}"),
    }
}

#[test]
fn a_text_seen_come_in_is_dated_now() {
    let mut transcript = Transcript::default();
    transcript.apply(text("m1"));
    assert!(time_of(&transcript, 0).is_some());
}

#[test]
fn a_stored_text_has_the_time_it_was_stored_with_or_none() {
    let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let mut transcript = Transcript::default();
    transcript.restore(vec![
        PastMessage::Agent(AgentEvent::Stamp(then)),
        PastMessage::Agent(text("m1")),
        PastMessage::Agent(text("m2")),
    ]);
    assert_eq!(time_of(&transcript, 0), Some(then));
    assert_eq!(time_of(&transcript, 1), None, "not dated, not made up");
    transcript.apply(text("m3"));
    assert!(
        time_of(&transcript, 2).is_some(),
        "what comes after is dated again"
    );
}
