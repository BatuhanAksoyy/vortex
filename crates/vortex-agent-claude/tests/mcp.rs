//! Replays asking how a session's MCP servers stand, turning one off and on,
//! and trying again one that cannot start.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod mcp {
    use vortex_agent::{AgentEvent, McpChange, McpServer, McpStatus, SessionCommand};
    use vortex_agent_claude::Translator;

    use super::common::output_lines;

    /// How the servers stood after each reply, `None` where it said only
    /// that something changed.
    fn replies() -> Vec<Option<Vec<McpServer>>> {
        let mut translator = Translator::default();
        let change = |name: &str, change| SessionCommand::ChangeMcp {
            name: name.into(),
            change,
        };
        for command in [
            SessionCommand::RefreshMcp,
            change("notes", McpChange::Turn(false)),
            SessionCommand::RefreshMcp,
            change("notes", McpChange::Turn(true)),
            change("linear", McpChange::Reconnect),
            SessionCommand::RefreshMcp,
        ] {
            assert!(translator.on_command(command).is_some());
        }
        let lines = output_lines("mcp");
        let events = lines.iter().flat_map(|line| translator.on_line(line));
        events
            .filter_map(|event| match event {
                AgentEvent::McpServers(servers) => Some(Some(servers)),
                AgentEvent::McpChanged => Some(None),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn servers_are_listed_with_their_tools_or_why_they_failed() {
        let replies = replies();
        let [notes, linear] = &replies[0].as_ref().unwrap()[..] else {
            panic!("two servers: {replies:?}");
        };
        assert_eq!(
            (notes.name.as_str(), notes.status),
            ("notes", McpStatus::Connected)
        );
        assert_eq!(notes.tools, ["read", "write"]);
        assert_eq!((notes.scope.as_str(), &notes.error), ("dynamic", &None));
        assert_eq!(linear.status, McpStatus::Failed);
        assert!(linear.error.as_deref().unwrap().starts_with("ENOENT"));
        assert!(linear.status.is_trouble());
    }

    #[test]
    fn a_change_is_told_and_shows_in_the_next_list() {
        let first = |reply: &Option<Vec<McpServer>>| reply.as_ref().map(|it| it[0].status);
        let statuses: Vec<Option<McpStatus>> = replies().iter().map(first).collect();
        let (on, off) = (Some(McpStatus::Connected), Some(McpStatus::Off));
        assert_eq!(statuses, [on, None, off, None, None, on]);
    }
}
