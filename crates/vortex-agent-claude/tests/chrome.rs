//! Claude in Chrome (fixture `chrome`): the CLI connects to the user's own
//! browser only when a session is started with `--chrome`, and asks about
//! each site through Vortex.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod chrome {
    use std::{cell::Cell, rc::Rc};

    use vortex_agent::{
        AgentBackend as _, AgentEvent, Decision, PermissionRequest, Remember, RuleScope,
        SessionCommand, SessionSpec, TurnOutcome,
    };
    use vortex_agent_claude::{ClaudeBackend, Translator};

    use super::common::{fixture_path, output_lines};

    /// Runs the recorded turn, allowing what it asks.
    fn run(chrome: bool) -> Vec<AgentEvent> {
        let vortex_agent::Session {
            pid: _,
            events,
            commands,
            driver,
        } = ClaudeBackend::new(env!("CARGO_BIN_EXE_fake-claude"))
            .with_chrome(Rc::new(Cell::new(chrome)))
            .spawn(SessionSpec {
                boosts: vortex_agent::Boosts::default(),
                cwd: std::env::temp_dir(),
                env: vec![(
                    "VORTEX_FAKE_CLAUDE_FIXTURE".into(),
                    fixture_path("chrome").to_string_lossy().into_owned(),
                )],
                model: None,
                mode: None,
                effort: None,
                resume: None,
                fork: false,
                tools: None,
                handoff: None,
            })
            .unwrap();
        let driver = std::thread::spawn(move || futures::executor::block_on(driver));
        commands
            .send_blocking(SessionCommand::Send("Open the page".into()))
            .unwrap();
        let mut seen = Vec::new();
        while let Ok(event) = events.recv_blocking() {
            if let AgentEvent::PermissionRequest(request) = &event {
                let _ = commands.send_blocking(SessionCommand::Permission {
                    request_id: request.id.clone(),
                    decision: Decision::Allow,
                });
            }
            seen.push(event);
        }
        driver.join().unwrap();
        seen
    }

    fn asked(translator: &mut Translator) -> PermissionRequest {
        output_lines("chrome")
            .iter()
            .flat_map(|line| translator.on_line(line))
            .find_map(|event| match event {
                AgentEvent::PermissionRequest(request) => Some(request),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn a_session_gets_chrome_only_when_it_is_on() {
        let events = run(true);
        assert!(events.contains(&AgentEvent::TurnEnded(TurnOutcome::Completed)));
        assert_eq!(events.last(), Some(&AgentEvent::Exited { error: None }));
        let without = run(false);
        assert!(matches!(
            without.last(),
            Some(AgentEvent::Exited { error: Some(message) }) if message.contains("--chrome")
        ));
    }

    #[test]
    fn a_site_is_asked_about_and_can_be_remembered() {
        let mut translator = Translator::default();
        let request = asked(&mut translator);
        assert_eq!(
            request.description.as_deref(),
            Some("Allow Claude in Chrome to navigate on example.com?")
        );
        let rule = "ClaudeInChromeDomain(example.com)";
        assert_eq!(request.remember, Some(Remember::Rules(vec![rule.into()])));
        let answer = translator
            .on_command(SessionCommand::Permission {
                request_id: request.id,
                decision: Decision::AllowAlways(RuleScope::Project),
            })
            .unwrap();
        let update = &answer["response"]["response"]["updatedPermissions"][0];
        assert_eq!(update["destination"], "localSettings");
        assert_eq!(update["rules"][0]["toolName"], "ClaudeInChromeDomain");
        assert_eq!(update["rules"][0]["ruleContent"], "example.com");
    }
}
