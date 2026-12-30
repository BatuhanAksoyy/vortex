use super::*;

#[test]
fn messages_have_the_shape_the_phone_reads() {
    let sent = FromPhone::Send {
        session: "s1".into(),
        text: "hi".into(),
        attachments: Vec::new(),
        waits: false,
        receipt: String::new(),
    };
    let json = serde_json::to_string(&sent).unwrap();
    assert_eq!(json, r#"{"type":"send","session":"s1","text":"hi"}"#);
    assert_eq!(serde_json::from_str::<FromPhone>(&json).unwrap(), sent);
    let status = serde_json::to_string(&SessionStatus::Asking).unwrap();
    assert_eq!(status, r#""asking""#);
    assert!(serde_json::from_str::<FromPhone>(r#"{"type":"nope"}"#).is_err());
}

#[test]
fn asking_for_earlier_rows_and_the_answer_round_trip() {
    let ask = FromPhone::Earlier {
        session: "c1".into(),
        before: 7,
    };
    let json = serde_json::to_string(&ask).unwrap();
    assert_eq!(json, r#"{"type":"earlier","session":"c1","before":7}"#);
    assert_eq!(serde_json::from_str::<FromPhone>(&json).unwrap(), ask);
    let told = ToPhone::Earlier {
        session: "c1".into(),
        entries: Vec::new(),
        done: true,
    };
    let json = serde_json::to_string(&told).unwrap();
    assert_eq!(
        json,
        r#"{"type":"earlier","session":"c1","entries":[],"done":true}"#
    );
    assert_eq!(serde_json::from_str::<ToPhone>(&json).unwrap(), told);
}

#[test]
fn the_messages_for_controls_round_trip_and_an_older_frame_still_reads() {
    let set = FromPhone::SetModel {
        session: "c1".into(),
        model: "opus".into(),
    };
    let json = serde_json::to_string(&set).unwrap();
    assert_eq!(
        json,
        r#"{"type":"set_model","session":"c1","model":"opus"}"#
    );
    assert_eq!(serde_json::from_str::<FromPhone>(&json).unwrap(), set);
    let new = r#"{"type":"new_session","from":"c1","harness":"claude"}"#;
    let new: FromPhone = serde_json::from_str(new).unwrap();
    assert_eq!(
        new,
        FromPhone::NewSession {
            from: "c1".into(),
            harness: "claude".into(),
            account: String::new()
        },
        "an account left out is none"
    );
    let answers = FromPhone::AnswerQuestions {
        session: "c1".into(),
        request: "r".into(),
        answers: vec!["Red, Blue".into(), "yes".into()],
    };
    let json = serde_json::to_string(&answers).unwrap();
    assert_eq!(serde_json::from_str::<FromPhone>(&json).unwrap(), answers);
    // A permission from a Vortex before questions existed has none.
    let older = r#"{"type":"permission","session":"c1","request":"r","title":"t","detail":"d"}"#;
    let ToPhone::Permission { questions, .. } = serde_json::from_str(older).unwrap() else {
        panic!("not a permission");
    };
    assert_eq!(questions, []);
    // Sessions from a Vortex before they carried harnesses.
    let older = r#"{"type":"sessions","sessions":[]}"#;
    let ToPhone::Sessions { harnesses, .. } = serde_json::from_str(older).unwrap() else {
        panic!("not sessions");
    };
    assert_eq!(harnesses, []);
    // Without a limit, as a Vortex that does not say sends it.
    assert!(
        !serde_json::to_string(&Controls::default())
            .unwrap()
            .contains("limit")
    );
    // Controls with fields missing, as a Vortex that sends fewer would.
    let sparse = r#"{"type":"controls","session":"c1"}"#;
    let ToPhone::Controls(controls) = serde_json::from_str(sparse).unwrap() else {
        panic!("not controls");
    };
    assert!(controls.models.is_empty() && !controls.running);
}

#[test]
fn meters_and_subagent_rows_have_the_shape_the_phone_reads() {
    let meter = crate::Meter {
        name: "Context window".into(),
        value: "50k of 200k".into(),
        percent: Some(25),
        ..crate::Meter::default()
    };
    let meters = ToPhone::Meters {
        session: "c1".into(),
        meters: vec![meter],
    };
    assert_eq!(
        serde_json::to_string(&meters).unwrap(),
        r#"{"type":"meters","session":"c1","meters":[{"name":"Context window","value":"50k of 200k","percent":25}]}"#
    );
    assert_eq!(
        serde_json::to_string(&EntryKind::Subagent).unwrap(),
        r#""subagent""#
    );
}

#[test]
fn commands_have_the_shape_the_phone_reads() {
    let commands = ToPhone::Commands {
        session: "c1".into(),
        commands: vec![
            crate::Command {
                name: "goal".into(),
                description: "Keep working until an objective is met".into(),
                hint: "[pause|resume|clear]".into(),
                aliases: Vec::new(),
            },
            crate::Command {
                name: "clear".into(),
                aliases: vec!["new".into()],
                ..crate::Command::default()
            },
        ],
    };
    assert_eq!(
        serde_json::to_string(&commands).unwrap(),
        r#"{"type":"commands","session":"c1","commands":[{"name":"goal","description":"Keep working until an objective is met","hint":"[pause|resume|clear]"},{"name":"clear","aliases":["new"]}]}"#
    );
}

#[test]
fn accounts_and_a_limit_have_the_shape_the_phone_reads() {
    let accounts = ToPhone::Accounts {
        harnesses: vec![crate::HarnessAccounts {
            id: "claude".into(),
            name: "Claude Code".into(),
            accounts: vec![crate::AccountUsage {
                id: String::new(),
                name: "me@example.com".into(),
                detail: "Max".into(),
                usual: true,
                meters: Vec::new(),
                limit: "Usage limit reached, resets 15:00".into(),
            }],
        }],
    };
    assert_eq!(
        serde_json::to_string(&accounts).unwrap(),
        r#"{"type":"accounts","harnesses":[{"id":"claude","name":"Claude Code","accounts":[{"id":"","name":"me@example.com","detail":"Max","usual":true,"limit":"Usage limit reached, resets 15:00"}]}]}"#
    );
    let limited = Controls {
        limit: "Usage limit reached".into(),
        ..Controls::default()
    };
    assert!(
        serde_json::to_string(&limited)
            .unwrap()
            .contains(r#""limit":"Usage limit reached""#)
    );
}

#[test]
fn the_themes_a_phone_may_wear_round_trip() {
    let palette = |color: &str| Palette {
        background: color.into(),
        surface: color.into(),
        text: color.into(),
        muted: color.into(),
        border: color.into(),
        accent: color.into(),
        on_accent: color.into(),
        danger: color.into(),
        success: color.into(),
        fill: color.into(),
        field: color.into(),
    };
    let themes = ToPhone::Themes {
        themes: vec![ThemeChoice {
            name: "Dracula".into(),
            look: Look::Dark,
            palette: palette("#282a36"),
        }],
    };
    let json = serde_json::to_value(&themes).unwrap();
    assert_eq!(json["type"], "themes");
    assert_eq!(json["themes"][0]["look"], "dark");
    assert_eq!(serde_json::from_value::<ToPhone>(json).unwrap(), themes);
}

#[test]
fn what_a_phone_asks_beyond_the_rows_and_what_it_gets_round_trip() {
    for ask in [
        FromPhone::Subagent {
            session: "c1".into(),
            entry: 7,
        },
        FromPhone::History {
            session: "c1".into(),
        },
        FromPhone::Commit {
            session: "c1".into(),
            id: "a1b2c3d".into(),
        },
    ] {
        let json = serde_json::to_string(&ask).unwrap();
        assert_eq!(serde_json::from_str::<FromPhone>(&json).unwrap(), ask);
    }
    let history = ToPhone::History {
        session: "c1".into(),
        commits: vec![CommitInfo {
            id: "a1b2c3d4".into(),
            subject: "Fix it".into(),
            author: "Ada".into(),
            date: "Dec 7, 2026, 10:15".into(),
            refs: vec![],
        }],
    };
    let json = serde_json::to_value(&history).unwrap();
    assert_eq!(json["type"], "history");
    assert!(json["commits"][0].get("refs").is_none(), "none to say");
    assert_eq!(serde_json::from_value::<ToPhone>(json).unwrap(), history);
    let processes = ToPhone::Processes {
        session: "c1".into(),
        processes: vec![ProcessRow {
            pid: 42,
            depth: 1,
            name: "cargo".into(),
            command: "cargo test".into(),
            cpu: "11%".into(),
            memory: "340.0 MB".into(),
            up: "3m".into(),
            cwd: None,
        }],
        more: 0,
    };
    let json = serde_json::to_value(&processes).unwrap();
    assert_eq!(json["type"], "processes");
    assert!(json["processes"][0].get("cwd").is_none(), "none to say");
    assert_eq!(serde_json::from_value::<ToPhone>(json).unwrap(), processes);
}

#[test]
fn a_session_and_a_request_from_an_older_vortex_still_read() {
    let older = r#"{"id":"c1","title":"t","project":"p","status":"idle"}"#;
    let session: Session = serde_json::from_str(older).unwrap();
    assert_eq!((session.ended, session.unasked), (None, false));
    assert_eq!(
        serde_json::to_string(&session).unwrap(),
        r#"{"id":"c1","title":"t","project":"p","status":"idle","harness":"","model":"","account":""}"#,
        "what is not known is not said"
    );
    let older = r#"{"type":"permission","session":"c1","request":"r","title":"t","detail":"d"}"#;
    let ToPhone::Permission { answers, .. } = serde_json::from_str(older).unwrap() else {
        panic!("not a permission");
    };
    assert_eq!(answers, Answers::default());
    let older = r#"{"type":"answer","session":"c1","request":"r","allow":true}"#;
    let answer: FromPhone = serde_json::from_str(older).unwrap();
    let FromPhone::Answer { lasting, note, .. } = &answer else {
        panic!("not an answer");
    };
    assert!(!lasting && note.is_empty());
    assert_eq!(serde_json::to_string(&answer).unwrap(), older);
}

#[test]
fn a_requests_answers_lie_beside_its_title() {
    let told = ToPhone::Permission {
        session: "c1".into(),
        request: "commit:1".into(),
        title: "Commit 2 files to retry?".into(),
        detail: String::new(),
        edit: false,
        questions: Vec::new(),
        answers: Answers {
            yes: "Commit".into(),
            no: "Reject".into(),
            note: true,
            ..Answers::default()
        },
    };
    let json = serde_json::to_string(&told).unwrap();
    assert!(
        json.ends_with(r#""yes":"Commit","no":"Reject","note":true}"#),
        "{json}"
    );
    assert_eq!(serde_json::from_str::<ToPhone>(&json).unwrap(), told);
}
