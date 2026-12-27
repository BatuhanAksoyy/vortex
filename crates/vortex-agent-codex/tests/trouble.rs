//! What Codex says as things go wrong, and what it asks about, replayed
//! from app-server sessions with a stand-in for the model.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod trouble {
    use serde_json::{Value, json};
    use vortex_agent::{
        AgentEvent, Decision, PermissionMode, PermissionRequest, Remember, RetryCause, RuleScope,
        SessionCommand, SubagentChange, SubagentEvent, TurnOutcome,
    };
    use vortex_agent_codex::{Start, Step, Translator};

    use super::common::{records, text, translate};

    fn start(mode: PermissionMode) -> Translator {
        Translator::new(Start {
            cwd: "/work".into(),
            mode,
            ..Start::default()
        })
    }

    /// Feeds the capture to `translator` up to the `nth` card it leads to.
    fn asked(translator: &mut Translator, name: &str, nth: usize) -> PermissionRequest {
        let mut cards = Vec::new();
        for (dir, msg) in records(name) {
            if dir == "in" {
                translator.on_sent(&msg.to_string());
                continue;
            }
            let events = translator.on_line(&msg.to_string()).events;
            cards.extend(events.into_iter().filter_map(|event| match event {
                AgentEvent::PermissionRequest(card) => Some(card),
                _ => None,
            }));
            if cards.len() > nth {
                return cards.remove(nth);
            }
        }
        panic!("{name} asks {} times", cards.len());
    }

    fn answer(translator: &mut Translator, card: &PermissionRequest, decision: Decision) -> Step {
        translator.on_command(SessionCommand::Permission {
            request_id: card.id.clone(),
            decision,
        })
    }

    #[test]
    fn a_server_that_does_not_answer_is_told_while_codex_asks_again() {
        let events = translate("trouble");
        let retries: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::Retrying(retry) => Some((retry.cause, retry.attempt, retry.of)),
                _ => None,
            })
            .collect();
        assert_eq!(retries[0], (RetryCause::Busy, 1, Some(2)));
        assert_eq!(retries.last(), Some(&(RetryCause::SignIn, 2, Some(2))));
        assert!(!text(&events).is_empty(), "the server answered in the end");
        let warned = events.iter().any(|event| {
            matches!(event, AgentEvent::Warning(told)
                if told.starts_with("The MCP server linear did not start: "))
        });
        assert!(warned, "{events:?}");
        let failed = events.iter().any(|event| {
            matches!(event, AgentEvent::TurnEnded(TurnOutcome::Failed(why)) if why.contains("401"))
        });
        assert!(failed);
    }

    #[test]
    fn a_patch_of_several_files_is_asked_about_with_what_it_does_to_each() {
        let mut translator = start(PermissionMode::AskBeforeEdits);
        let card = asked(&mut translator, "changes", 0);
        let changes = card.input["changes"].as_array().unwrap();
        let told: Vec<(&str, &str)> = changes
            .iter()
            .map(|change| {
                let path = change["file_path"].as_str().unwrap();
                (change["tool"].as_str().unwrap(), path)
            })
            .collect();
        assert_eq!(
            told,
            [
                ("Delete", "/work/notes.md"),
                ("Write", "/work/queue.js"),
                ("Edit", "/work/store.js"),
            ]
        );
        assert_eq!(changes[0]["content"], "hello\n");
        assert!(
            changes[2]["patch"]
                .as_str()
                .unwrap()
                .contains("+let a = 2;")
        );
    }

    #[test]
    fn accepting_edits_from_now_on_asks_about_none_after() {
        let mut translator = start(PermissionMode::AskBeforeEdits);
        let card = asked(&mut translator, "changes", 0);
        let step = answer(
            &mut translator,
            &card,
            Decision::AllowAlways(RuleScope::Session),
        );
        assert_eq!(step.out[0]["result"]["decision"], "accept");
        let mode = AgentEvent::ModeChanged(PermissionMode::EditAutomatically);
        assert_eq!(step.events, [mode]);

        // The turn under way still asks, by the policy it started with.
        let asks = |msg: &Value| msg["method"] == "item/fileChange/requestApproval";
        let again = records("changes").into_iter().find(|(_, msg)| asks(msg));
        let step = translator.on_line(&again.unwrap().1.to_string());
        assert_eq!(step.events, [], "nobody is asked");
        assert_eq!(step.out[0]["result"]["decision"], "accept");
    }

    #[test]
    fn a_commands_rule_is_offered_for_what_it_is_every_project() {
        let mut translator = start(PermissionMode::AskBeforeEdits);
        let card = asked(&mut translator, "changes", 2);
        assert!(matches!(card.remember, Some(Remember::RulesEverywhere(_))));
        let step = answer(
            &mut translator,
            &card,
            Decision::AllowAlways(RuleScope::User),
        );
        assert!(step.out[0]["result"]["decision"]["acceptWithExecpolicyAmendment"].is_object());
    }

    #[test]
    fn a_running_commands_output_comes_as_it_prints() {
        let printed: String = translate("changes")
            .into_iter()
            .filter_map(|event| match event {
                AgentEvent::ToolOutput { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        assert!(printed.ends_with("line 3\n"), "{printed}");
    }

    #[test]
    fn access_beyond_the_folder_is_asked_about_and_given_as_asked() {
        let mut translator = start(PermissionMode::EditAutomatically);
        let card = asked(&mut translator, "grant", 0);
        assert_eq!(card.input["write"], json!(["/srv/shared"]));
        let reason = "The shared folder holds the assets.";
        assert_eq!(card.description.as_deref(), Some(reason));
        let step = answer(&mut translator, &card, Decision::Allow);
        let given = records("grant")
            .into_iter()
            .find(|(dir, msg)| dir == "in" && msg["result"].is_object());
        assert_eq!(
            step.out,
            [given.unwrap().1],
            "as the captured client gave it"
        );
    }

    #[test]
    fn a_plan_is_asked_about_and_carried_out_in_the_mode_from_before() {
        let mut translator = start(PermissionMode::EditAutomatically);
        translator.on_command(SessionCommand::SetMode(PermissionMode::Plan));
        let card = asked(&mut translator, "plan", 0);
        assert_eq!(card.tool, "ExitPlanMode");
        assert!(
            card.input["plan"]
                .as_str()
                .unwrap()
                .starts_with("# Offline queue")
        );

        let ask = translator.on_command(SessionCommand::Send("And tests?".into()));
        let mode = &ask.out[0]["params"]["collaborationMode"];
        assert_eq!(mode["mode"], "plan");

        let step = answer(&mut translator, &card, Decision::Allow);
        let turn = &step.out[0]["params"];
        assert_eq!(turn["input"][0]["text"], "Implement the plan.");
        assert_eq!(turn["collaborationMode"]["mode"], "default");
        let mode = AgentEvent::ModeChanged(PermissionMode::EditAutomatically);
        assert!(step.events.contains(&mode), "{:?}", step.events);
    }

    #[test]
    fn a_plan_goes_on_in_a_mode_picked_as_it_is_agreed_to() {
        let mut translator = start(PermissionMode::EditAutomatically);
        translator.on_command(SessionCommand::SetMode(PermissionMode::Plan));
        let card = asked(&mut translator, "plan", 0);
        translator.on_command(SessionCommand::SetMode(PermissionMode::AskBeforeEdits));
        let step = answer(&mut translator, &card, Decision::Allow);
        let mode = AgentEvent::ModeChanged(PermissionMode::AskBeforeEdits);
        assert!(step.events.contains(&mode), "{:?}", step.events);
    }

    #[test]
    fn a_stricter_mode_mid_turn_says_when_it_applies() {
        let mut translator = start(PermissionMode::BypassPermissions);
        for (dir, msg) in records("turn") {
            if msg["method"] == "turn/start" {
                translator.on_command(SessionCommand::Send("go".into()));
            }
            if dir == "in" {
                translator.on_sent(&msg.to_string());
            } else {
                translator.on_line(&msg.to_string());
            }
            if msg["method"] == "turn/started" {
                break;
            }
        }
        let ask = PermissionMode::AskBeforeEdits;
        let mut pick = |mode| translator.on_command(SessionCommand::SetMode(mode)).events;
        let events = pick(ask);
        assert_eq!(events[0], AgentEvent::ModeChanged(ask));
        assert!(matches!(&events[1], AgentEvent::Note(said) if said.contains("next message")));
        assert_eq!(pick(PermissionMode::Plan).len(), 1, "once a turn");
    }

    #[test]
    fn a_plan_turned_down_starts_nothing() {
        let mut translator = start(PermissionMode::Plan);
        let card = asked(&mut translator, "plan", 0);
        let step = answer(&mut translator, &card, Decision::Deny { feedback: None });
        assert_eq!(step.out, [] as [Value; 0]);
        assert!(matches!(
            step.events.as_slice(),
            [AgentEvent::ToolResult { is_error: true, .. }]
        ));
    }

    #[test]
    fn a_web_search_names_what_it_looked_for() {
        let events = translate("search");
        let told = events.iter().any(|event| {
            matches!(event, AgentEvent::ToolInput { input, .. } if input["query"] == "gpui tab index")
        });
        assert!(told, "{events:?}");
    }

    #[test]
    fn a_finished_subagent_says_what_it_took() {
        let events = translate("subagent");
        let usage = events.iter().find_map(|event| match event {
            AgentEvent::Subagent(SubagentEvent {
                change: SubagentChange::Finished { usage, .. },
                ..
            }) => *usage,
            _ => None,
        });
        let usage = usage.unwrap();
        assert_eq!(usage.tokens, 13_965);
        assert!(usage.duration.as_secs() > 1, "{usage:?}");
    }
}
