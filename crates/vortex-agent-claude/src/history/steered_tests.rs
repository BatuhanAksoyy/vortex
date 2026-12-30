use vortex_agent::{AgentEvent, PastMessage};

use super::{list, messages, messages::user_prompt, search};

/// A conversation two messages were sent into while its turn ran, the second
/// with a picture (capture.py steered).
const STORED: &str = include_str!("../../tests/fixtures/steered-session.jsonl");

#[test]
fn messages_sent_while_a_turn_ran_come_back_where_they_were_sent() {
    let shown = messages(STORED);
    let told: Vec<(&str, usize)> = shown
        .iter()
        .filter_map(|message| match message {
            PastMessage::User(message) => {
                assert!(message.sent_at.is_some(), "{message:?}");
                Some((message.text.as_str(), message.pictures.len()))
            }
            PastMessage::Agent(AgentEvent::ToolResult { .. }) => Some(("result", 0)),
            PastMessage::Agent(AgentEvent::TextDelta { text, .. }) => Some((text, 0)),
            PastMessage::Agent(_) => None,
        })
        .collect();
    assert_eq!(
        told,
        [
            ("Add an offline queue.", 0),
            ("result", 0),
            ("Also update the README.", 0),
            ("In this red.", 1),
            ("Both done.", 0),
        ]
    );
}

#[test]
fn the_last_message_shows_though_the_turn_never_answered_it() {
    let lines = STORED.lines();
    let cut: Vec<&str> = lines
        .take_while(|line| !line.contains("Both done."))
        .collect();
    let shown = messages(&cut.join("\n"));
    let last = shown.last();
    assert!(
        matches!(last, Some(PastMessage::User(message)) if message.text == "In this red."),
        "{last:?}"
    );
}

#[test]
fn they_are_found_by_their_words() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("s.jsonl"), STORED).unwrap();
    let dirs = [dir.path().to_owned()];
    let found = futures::executor::block_on(search(&dirs, "readme"));
    assert_eq!(found.len(), 1);
}

#[test]
fn a_command_the_cli_queued_for_itself_is_not_the_users() {
    let of_mode = |mode: &str| {
        serde_json::json!({"type": "attachment", "uuid": "q", "attachment":
            {"type": "queued_command", "prompt": "ls", "commandMode": mode}})
    };
    assert_eq!(user_prompt(&of_mode("prompt")).as_deref(), Some("ls"));
    assert_eq!(user_prompt(&of_mode("bash")), None);
}

#[test]
fn a_conversation_that_starts_with_a_picture_is_listed() {
    let dir = tempfile::tempdir().unwrap();
    let picture = serde_json::json!({"type": "image", "source": {
        "type": "base64", "media_type": "image/png", "data": "A".repeat(300_000)}});
    let line = |content: serde_json::Value| {
        let message = serde_json::json!({"role": "user", "content": content});
        serde_json::json!({"type": "user", "uuid": "u", "message": message}).to_string()
    };
    let text = serde_json::json!({"type": "text", "text": "why is this\nbutton cut off"});
    let answer = r#"{"type":"assistant","uuid":"a","parentUuid":"u","message":{"content":[{"type":"text","text":"It is not."}]}}"#;
    for (name, content) in [
        ("asked", serde_json::json!([picture, text])),
        ("alone", serde_json::json!([picture])),
        ("long", serde_json::json!("word ".repeat(100_000))),
    ] {
        let stored = format!("{}\n{answer}\n", line(content));
        std::fs::write(dir.path().join(format!("{name}.jsonl")), stored).unwrap();
    }
    let mut listed: Vec<(String, String)> = list(&[dir.path().to_owned()])
        .unwrap()
        .into_iter()
        .map(|session| (session.id, session.title.chars().take(20).collect()))
        .collect();
    listed.sort();
    let names = [
        ("alone", "Untitled"),
        ("asked", "why is this button c"),
        ("long", "word word word word "),
    ];
    assert_eq!(listed, names.map(|(id, title)| (id.into(), title.into())));
}

#[test]
fn the_fixture_holds_no_personal_data() {
    for needle in ["/home/", "/Users/", "/tmp/", "@"] {
        assert!(!STORED.contains(needle), "contains {needle:?}");
    }
}
