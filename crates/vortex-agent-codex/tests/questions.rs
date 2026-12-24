//! Questions Codex asks the user, replayed from a captured app-server
//! session.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod questions {
    use serde_json::Value;
    use vortex_agent::{AgentEvent, Decision, PermissionRequest, SessionCommand};
    use vortex_agent_codex::{Start, Translator};

    use super::common::{records, text, translate};

    fn asked() -> Value {
        let mut records = records("question").into_iter();
        let asked = records.find(|(_, msg)| msg["method"] == "item/tool/requestUserInput");
        asked.unwrap().1
    }

    fn card(events: &[AgentEvent]) -> PermissionRequest {
        let mut cards = events.iter().filter_map(|event| match event {
            AgentEvent::PermissionRequest(request) => Some(request.clone()),
            _ => None,
        });
        cards.next().unwrap()
    }

    #[test]
    fn a_question_shows_the_card_and_its_answer_stays_in_the_chat() {
        let mut translator = Translator::new(Start::default());
        let step = translator.on_line(&asked().to_string());
        let card = card(&step.events);
        let question = &card.questions[0];
        assert_eq!(question.text, "Where should the notes be kept?");
        assert_eq!(question.options[1].label, "JSON files");
        assert!(matches!(&step.events[0], AgentEvent::ToolCall(call) if call.id == "call_1"));

        let step = translator.on_command(SessionCommand::Permission {
            request_id: card.id,
            decision: Decision::Answer(vec!["JSON files".to_owned()]),
        });
        let recorded = records("question")
            .into_iter()
            .find(|(dir, msg)| dir == "in" && msg["result"]["answers"].is_object())
            .unwrap();
        assert_eq!(step.out, [recorded.1], "as the captured client answered");
        let [AgentEvent::ToolResult { id, output, .. }] = step.events.as_slice() else {
            panic!("{:?}", step.events);
        };
        assert_eq!(id, "call_1");
        assert!(output.contains("\"Where should the notes be kept?\"=\"JSON files\". "));
        assert_eq!(text(&translate("question")), "Stored.");
    }

    #[test]
    fn a_question_turned_down_still_gets_an_answer() {
        let mut translator = Translator::new(Start::default());
        let step = translator.on_line(&asked().to_string());
        let step = translator.on_command(SessionCommand::Permission {
            request_id: card(&step.events).id,
            decision: Decision::Deny {
                feedback: Some("I'd rather not.".to_owned()),
            },
        });
        let answers = &step.out[0]["result"]["answers"];
        assert_eq!(answers["storage"]["answers"][0], "I'd rather not.");
    }
}
