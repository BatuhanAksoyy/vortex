//! When the stored messages were sent.

use std::time::SystemTime;

use vortex_agent::PastMessage;

use super::{STORED, messages};

#[test]
fn a_stored_message_tells_when_it_was_sent() {
    let sent: Vec<SystemTime> = messages(STORED)
        .iter()
        .filter_map(|message| match message {
            PastMessage::User(message) => message.sent_at,
            PastMessage::Agent(_) => None,
        })
        .collect();
    assert_eq!(sent.len(), 2, "both messages");
    assert!(sent[0] <= sent[1]);
}

#[test]
fn each_stored_text_of_the_agent_is_told_when_it_was_written() {
    use vortex_agent::AgentEvent;

    let messages = messages(STORED);
    let texts: Vec<usize> = (0..messages.len())
        .filter(|&at| {
            matches!(
                messages[at],
                PastMessage::Agent(AgentEvent::TextDelta { .. })
            )
        })
        .collect();
    assert_eq!(texts.len(), 2, "both replies");
    for at in texts {
        assert!(
            matches!(messages[at - 1], PastMessage::Agent(AgentEvent::Stamp(_))),
            "{:?}",
            messages[at - 1]
        );
    }
}
