use serde_json::json;

use super::*;

fn card(agent: &str, tool: &str, input: serde_json::Value) -> (String, String) {
    let request = PermissionRequest {
        id: "1".into(),
        tool: tool.into(),
        input,
        description: None,
        remember: None,
        questions: Vec::new(),
        subagent: None,
    };
    describe(&request, Path::new("/"), agent)
}

#[test]
fn terminal_calls_say_where_they_type() {
    let run = card(
        "Claude",
        "mcp__vortex__terminal_run",
        json!({"command": "bun dev"}),
    );
    assert_eq!(
        run,
        (
            "Run this command in a new terminal?".into(),
            "bun dev".into()
        )
    );
    let send = card(
        "Claude",
        "mcp__vortex__terminal_send",
        json!({"terminal": 2, "text": "y", "keys": ["enter"]}),
    );
    assert_eq!(
        send,
        ("Type this into terminal 2?".into(), "y\nKeys: enter".into())
    );
}

#[test]
fn a_session_to_start_shows_what_it_is_told() {
    let input = json!({"message": "Fix the login.\nRun the tests.", "worktree": "fix-login"});
    let (title, detail) = card("Claude", "mcp__vortex__session_start", input);
    assert_eq!(
        title,
        "Allow Claude to start another session in a new worktree, fix-login?"
    );
    assert_eq!(detail, "Fix the login.\nRun the tests.");
}

#[test]
fn a_script_is_shown_whole() {
    let code = "const a = 1;\nreturn a;";
    let (title, detail) = card("OpenCode", "Script", json!({ "code": code }));
    assert_eq!(title, "Allow OpenCode to run this script?");
    assert_eq!(detail, code);
}

#[test]
fn the_card_names_the_chats_own_agent() {
    let (title, _) = card("Codex", "Bash", json!({"command": "ls"}));
    assert_eq!(title, "Allow Codex to run this command?");
}
