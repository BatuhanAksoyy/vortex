use super::*;

fn at(percent: u8) -> UsageWindow {
    UsageWindow {
        percent,
        resets_at: None,
    }
}

fn key() -> AccountKey {
    ("claude", Some("work".into()))
}

#[test]
fn only_the_rise_during_the_chat_s_turns_counts() {
    let chat = EntityId::from(1);
    let mut ledger = Ledger::default();
    ledger.reported(key(), Some(at(30)));
    ledger.request_started(key(), chat);
    ledger.reported(key(), Some(at(36)));
    ledger.turn_ended(&key(), chat);
    ledger.reported(key(), Some(at(40)));
    assert_eq!(
        ledger.share(&key(), chat),
        Some(10),
        "its turn and the report after"
    );
    ledger.reported(key(), Some(at(45)));
    assert_eq!(ledger.share(&key(), chat), Some(10), "another's work");
    ledger.reported(key(), Some(at(2)));
    assert_eq!(ledger.share(&key(), chat), None, "a new window");
}

#[test]
fn a_chat_idle_while_another_ran_is_not_given_its_rise() {
    let (idle, busy) = (EntityId::from(1), EntityId::from(2));
    let mut ledger = Ledger::default();
    ledger.reported(key(), Some(at(30)));
    ledger.request_started(key(), busy);
    ledger.reported(key(), Some(at(45)));
    ledger.turn_ended(&key(), busy);
    ledger.reported(key(), Some(at(45)));
    ledger.request_started(key(), idle);
    ledger.reported(key(), Some(at(47)));
    assert_eq!(ledger.share(&key(), idle), Some(2));
    assert_eq!(ledger.share(&key(), busy), Some(15));
}

#[test]
fn chats_running_at_once_split_the_rise() {
    let (a, b) = (EntityId::from(1), EntityId::from(2));
    let mut ledger = Ledger::default();
    ledger.reported(key(), Some(at(10)));
    ledger.request_started(key(), a);
    ledger.request_started(key(), b);
    ledger.reported(key(), Some(at(20)));
    assert_eq!(ledger.share(&key(), a), Some(5));
    assert_eq!(ledger.share(&key(), b), Some(5));
    ledger.reported(key(), Some(at(20)));
    assert_eq!(
        ledger.share(&key(), a),
        Some(5),
        "the same rise counts once"
    );
}

#[test]
fn an_older_report_of_the_window_changes_nothing() {
    let chat = EntityId::from(1);
    let resets = SystemTime::UNIX_EPOCH + Duration::from_hours(5);
    let window = |percent| UsageWindow {
        percent,
        resets_at: Some(resets),
    };
    let mut ledger = Ledger::default();
    ledger.reported(key(), Some(window(30)));
    ledger.request_started(key(), chat);
    ledger.reported(key(), Some(window(40)));
    ledger.reported(key(), Some(window(35)));
    assert_eq!(ledger.share(&key(), chat), Some(10));
    ledger.reported(key(), Some(window(42)));
    assert_eq!(ledger.share(&key(), chat), Some(12));
}

#[test]
fn each_account_keeps_its_own_window() {
    let chat = EntityId::from(1);
    let other = ("claude", None);
    let mut ledger = Ledger::default();
    ledger.reported(key(), Some(at(10)));
    ledger.request_started(key(), chat);
    ledger.reported(key(), Some(at(14)));
    ledger.reported(other.clone(), Some(at(80)));
    assert_eq!(ledger.share(&key(), chat), Some(4));
    assert_eq!(ledger.share(&other, chat), None);
}
