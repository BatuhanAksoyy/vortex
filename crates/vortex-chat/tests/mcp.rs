//! The MCP servers button and its panel: how each server stands, turning
//! one off and trying one again.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod mcp {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use vortex_agent::{AgentEvent, McpChange, McpServer, McpStatus, SessionCommand};
    use vortex_chat::Status;

    use super::common::Harness;

    fn server(name: &str, status: McpStatus) -> McpServer {
        McpServer {
            name: name.into(),
            status,
            scope: "user".into(),
            tools: vec!["read".into(), "write".into()],
            ..McpServer::default()
        }
    }

    fn click(harness: &Harness, cx: &mut TestAppContext, id: &'static str) {
        harness.with_window(cx, |window, cx| window.click(id, cx));
    }

    fn there(harness: &Harness, cx: &mut TestAppContext, id: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find(id).is_some())
    }

    fn said(harness: &Harness, cx: &mut TestAppContext, label: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find_by_label(label).is_some())
    }

    #[gpui_kit::test]
    fn the_button_is_there_with_servers_and_tells_of_trouble(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.emit(cx, AgentEvent::McpServers(Vec::new()));
        assert!(!there(&harness, cx, "chat-mcp"));
        let notes = server("notes", McpStatus::Connected);
        harness.emit(cx, AgentEvent::McpServers(vec![notes.clone()]));
        assert!(said(&harness, cx, "MCP servers"));
        let linear = McpServer {
            error: Some("no such file".into()),
            ..server("linear", McpStatus::Failed)
        };
        harness.emit(cx, AgentEvent::McpServers(vec![notes, linear]));
        assert!(said(&harness, cx, "MCP servers: linear did not start"));
        harness.commands();
        click(&harness, cx, "chat-mcp");
        assert_eq!(harness.commands(), [SessionCommand::RefreshMcp]);
        assert!(said(&harness, cx, "notes: 2 tools · set up by you"));
        assert!(said(&harness, cx, "linear: Did not start: no such file"));
        // As a session tells them when it starts.
        let brief = McpServer {
            name: "notes".into(),
            status: McpStatus::Connected,
            ..McpServer::default()
        };
        harness.emit(cx, AgentEvent::McpServers(vec![brief]));
        assert!(said(&harness, cx, "notes: 2 tools · set up by you"));
        assert_eq!(harness.status(cx), Status::Idle);
    }

    #[gpui_kit::test]
    fn a_server_is_turned_off_and_another_tried_again(cx: &mut TestAppContext) {
        let harness = Harness::new(cx);
        harness.type_and_send(cx, "look at the notes");
        let servers = vec![
            server("notes", McpStatus::Connected),
            server("linear", McpStatus::NeedsSignIn),
        ];
        harness.emit(cx, AgentEvent::McpServers(servers.clone()));
        click(&harness, cx, "chat-mcp");
        harness.commands();
        let change = |name: &str, change| SessionCommand::ChangeMcp {
            name: name.into(),
            change,
        };
        click(&harness, cx, "mcp-switch-notes");
        assert_eq!(
            harness.commands(),
            [change("notes", McpChange::Turn(false))]
        );
        assert!(said(&harness, cx, "notes: Changing…"));
        harness.emit(cx, AgentEvent::McpChanged);
        assert_eq!(harness.commands(), [SessionCommand::RefreshMcp]);
        let mut now = servers;
        now[0].status = McpStatus::Off;
        harness.emit(cx, AgentEvent::McpServers(now));
        assert!(said(&harness, cx, "notes: Off · set up by you"));
        click(&harness, cx, "mcp-again-linear");
        assert_eq!(harness.commands(), [change("linear", McpChange::Reconnect)]);
        click(&harness, cx, "mcp-switch-notes");
        assert_eq!(harness.commands(), [], "one at a time");
    }
}
