//! What a turn refuses: a message while a review runs, and to be stopped
//! before Codex says that it started. Played from a live capture, in which
//! the user's config opens the network to a turn's sandbox.

use serde_json::Value;
use vortex_agent::{AgentEvent, Message, Picture, SessionCommand, TurnOutcome};
use vortex_agent_codex::{Start, Step, Translator};

use super::super::common::{records, text};

/// The capture, fed to a translator up to what the capture sent next.
struct Played {
    translator: Translator,
    left: std::vec::IntoIter<(String, Value)>,
}

impl Played {
    fn new() -> Self {
        Self {
            translator: Translator::new(Start::default()),
            left: records("refused").into_iter(),
        }
    }

    /// Feeds the server's words up to the request number `at` of `method`,
    /// and returns that one and what they led to.
    fn until(&mut self, method: &str, at: usize) -> (Value, Vec<AgentEvent>, Vec<Value>) {
        let mut seen = 0;
        let is_it = |(dir, msg): &(String, Value)| {
            seen += usize::from(dir == "in" && msg["method"] == method);
            seen == at
        };
        let place = self.left.as_slice().iter().position(is_it).unwrap();
        let before: Vec<_> = self.left.by_ref().take(place).collect();
        let (mut events, mut out) = (Vec::new(), Vec::new());
        for (dir, msg) in before {
            if dir == "in" {
                self.translator.on_sent(&msg.to_string());
                continue;
            }
            let step = self.translator.on_line(&msg.to_string());
            events.extend(step.events);
            out.extend(step.out);
        }
        let (_, next) = self.left.next().unwrap();
        (next, events, out)
    }

    /// Answers the request in `step` with what the server says next.
    fn answer(&mut self, step: &Step) -> Step {
        let (_, mut answer) = self.left.next().unwrap();
        answer["id"] = step.out[0]["id"].clone();
        self.translator.on_line(&answer.to_string())
    }
}

fn picture() -> Message {
    let (_, sent) = records("refused")
        .into_iter()
        .find(|(_, msg)| msg["method"] == "turn/steer")
        .unwrap();
    let url = sent["params"]["input"][1]["url"].as_str().unwrap();
    let data = url.strip_prefix("data:image/png;base64,").unwrap();
    let data = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, data);
    Message {
        text: "Which colour is this?".to_owned(),
        pictures: vec![Picture {
            media_type: "image/png".to_owned(),
            data: data.unwrap().into(),
        }],
        ..Message::default()
    }
}

#[test]
fn a_message_a_review_does_not_take_goes_once_it_ends() {
    let mut played = Played::new();
    let (steered, ..) = played.until("turn/steer", 1);
    let step = played
        .translator
        .on_command(SessionCommand::Steer(picture()));
    assert_eq!(step.out[0]["params"], steered["params"]);
    assert_eq!(played.answer(&step), Step::default(), "it waits");
    let (next, events, out) = played.until("turn/start", 1);
    let ended = |event: &AgentEvent| matches!(event, AgentEvent::TurnEnded(_));
    assert!(!events.iter().any(ended), "the work goes on: {events:?}");
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0]["method"], "turn/start");
    assert_eq!(out[0]["params"]["input"], next["params"]["input"]);
    // As the user's config has it, which Codex forgets for a turn.
    let sandbox = &out[0]["params"]["sandboxPolicy"];
    assert_eq!(sandbox["type"], "workspaceWrite");
    assert_eq!(sandbox["networkAccess"], true);
    assert_eq!(sandbox["writableRoots"], serde_json::json!(["/srv/shared"]));
    let (_, events, _) = played.until("turn/start", 1);
    assert_eq!(text(&events), "It is red.");
    assert_eq!(events.iter().filter(|event| ended(event)).count(), 1);
}

#[test]
fn a_message_is_told_not_sent_when_the_review_is_stopped() {
    let mut played = Played::new();
    played.until("turn/steer", 1);
    let step = played
        .translator
        .on_command(SessionCommand::Steer(picture()));
    played.answer(&step);
    let stopped = serde_json::json!({ "method": "turn/completed", "params": {
        "threadId": step.out[0]["params"]["threadId"],
        "turn": { "id": "t", "items": [], "status": "interrupted" },
    }});
    let step = played.translator.on_line(&stopped.to_string());
    let note = "Not sent, as the turn ended before it: Which colour is this?";
    assert!(step.events.contains(&AgentEvent::Note(note.to_owned())));
    assert_eq!(
        step.events.last(),
        Some(&AgentEvent::TurnEnded(TurnOutcome::Interrupted))
    );
    assert_eq!(step.out, [Value::Null; 0]);
}

#[test]
fn a_turn_is_stopped_as_soon_as_it_starts() {
    let mut played = Played::new();
    played.until("turn/start", 2);
    let sent = played
        .translator
        .on_command(SessionCommand::Send("Now paint the door.".into()));
    assert_eq!(sent.out[0]["method"], "turn/start");
    let stop = played.translator.on_command(SessionCommand::Interrupt);
    assert_eq!(stop, Step::default(), "there is no turn to stop yet");
    played.answer(&sent);
    // The capture asked too soon, and once more when the turn started.
    let (_, _, early) = played.until("turn/interrupt", 1);
    assert_eq!(early, [Value::Null; 0]);
    let (in_time, _, out) = played.until("turn/interrupt", 1);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0]["params"], in_time["params"]);
    let (_, events, _) = played.until("thread/read", 1);
    assert_eq!(
        events.last(),
        Some(&AgentEvent::TurnEnded(TurnOutcome::Interrupted))
    );
}

#[test]
fn a_message_stopped_before_codex_is_there_never_goes() {
    let mut played = Played::new();
    let translator = &mut played.translator;
    let sent = translator.on_command(SessionCommand::Send("hello".into()));
    assert_eq!(sent, Step::default(), "it waits for the thread");
    let stopped = translator.on_command(SessionCommand::Interrupt);
    assert_eq!(
        stopped.events,
        [AgentEvent::TurnEnded(TurnOutcome::Interrupted)]
    );
    let (_, _, out) = played.until("review/start", 1);
    assert!(out.iter().all(|sent| sent["method"] != "turn/start"));
}
