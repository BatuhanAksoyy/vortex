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
