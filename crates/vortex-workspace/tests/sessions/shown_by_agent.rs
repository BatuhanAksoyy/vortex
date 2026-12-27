//! What an agent shows through Vortex's tools, asked over the socket its
//! tool server talks to.

use std::{
    io::{BufRead as _, BufReader, Write as _},
    path::Path,
    process::Command,
    time::Duration,
};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext};
use serde_json::{Value, json};
use vortex_agent::ToolServer;

use super::super::common::{Stored, chats, click, labels, no_accounts, open_with, spawned};
use super::marks::update;

fn git(root: &Path, args: &[&str]) {
    let run = Command::new("git").arg("-C").arg(root).args(args).output();
    assert!(run.expect("git").status.success(), "{args:?}");
}

/// A repository with `notes.txt` changed since its commit.
fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("notes.txt"), "one\ntwo\nthree\n").expect("write");
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "Start"]);
    std::fs::write(dir.path().join("notes.txt"), "one\ntwo\nfour\n").expect("write");
    dir
}

fn open(cx: &mut TestAppContext, backend: &Stored, root: &Path, data: &Path) -> AnyWindowHandle {
    // The tool calls come from the bridge's own threads.
    cx.executor().allow_parking();
    let kept = data.join("layout.json");
    let folder = Some(root.to_path_buf());
    let window = open_with(cx, backend.clone(), no_accounts(), folder, move |it| {
        it.keeping_data_beside(&kept)
    });
    cx.update_window(window, |_, window, _| window.activate_window())
        .expect("window");
    window
}

/// The tools of the session started as number `at`.
fn tools(backend: &Stored, at: usize) -> ToolServer {
    let started = backend.0.borrow();
    started[at].tools.clone().expect("Vortex's tools")
}

/// Calls `name` as the agent does: its answer, and whether it is a refusal.
fn call(
    cx: &mut TestAppContext,
    server: &ToolServer,
    name: &str,
    arguments: &Value,
) -> (String, bool) {
    let value = |name: &str| {
        let mut env = server.env.iter();
        let found = env.find_map(|(key, value)| (key == name).then(|| value.clone()));
        found.expect("in the server's environment")
    };
    let (socket, token) = (value("VORTEX_BRIDGE"), value("VORTEX_BRIDGE_TOKEN"));
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": name, "arguments": arguments}});
    let asked = std::thread::spawn(move || {
        let mut stream = vortex_bridge::Stream::connect(socket).expect("connect");
        writeln!(stream, "{token}\n{request}").expect("ask");
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).expect("read");
        serde_json::from_str::<Value>(&answer).expect("JSON")
    });
    while !asked.is_finished() {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
    let answer = asked.join().expect("answered");
    let result = &answer["result"];
    let text = result["content"][0]["text"].as_str().expect("text");
    (text.to_owned(), result["isError"] == true)
}

fn shows(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
    .expect("window")
}

#[gpui_kit::test]
fn an_agent_opens_a_file_and_leaves_the_keyboard(cx: &mut TestAppContext) {
    let (root, data) = (repository(), tempfile::tempdir().expect("temp dir"));
    let backend = Stored::default();
    let window = open(cx, &backend, root.path(), data.path());
    let agent = tools(&backend, 0);
    click(cx, window, "chat-composer");
    let notes = json!({"path": "notes.txt", "line": 3});
    let (said, refused) = call(cx, &agent, "open_file", &notes);
    assert!(!refused, "{said}");
    assert!(shows(cx, window, "editor-pane"));
    // Asks for leave once sent, which it is where the keys still go to it.
    update(cx, window, |window, cx| window.input("ask:first", cx));
    update(cx, window, |window, cx| window.press("enter", cx));
    let (listed, _) = call(cx, &agent, "session_list", &json!({}));
    assert!(listed.contains("waits for the user"), "{listed}");

    click(cx, window, "editor-pane");
    let (said, refused) = call(cx, &agent, "open_file", &notes);
    assert!(refused && said.contains("typing"), "{said}");
    let missing = json!({"path": "gone.txt"});
    assert!(call(cx, &agent, "open_file", &missing).1);
}

#[gpui_kit::test]
fn an_agent_shows_what_changed(cx: &mut TestAppContext) {
    let (root, data) = (repository(), tempfile::tempdir().expect("temp dir"));
    let backend = Stored::default();
    let window = open(cx, &backend, root.path(), data.path());
    let agent = tools(&backend, 0);
    let (said, refused) = call(cx, &agent, "show_changes", &json!({"path": "notes.txt"}));
    assert!(!refused, "{said}");
    assert_eq!(labels(cx, window, "notes.txt: Modified"), 1);
    let unchanged = json!({"path": "other.txt"});
    let (said, refused) = call(cx, &agent, "show_changes", &unchanged);
    assert!(refused, "{said}");
    assert_eq!(said, "other.txt has no uncommitted changes.");
}

#[gpui_kit::test]
fn an_agent_starts_a_session_and_shows_it_beside_its_own(cx: &mut TestAppContext) {
    let (root, data) = (repository(), tempfile::tempdir().expect("temp dir"));
    let backend = Stored::default();
    let window = open(cx, &backend, root.path(), data.path());
    let agent = tools(&backend, 0);
    let before = spawned(&backend);
    let message = json!({"message": "Tidy the notes", "worktree": "tidy notes"});
    let (said, refused) = call(cx, &agent, "session_start", &message);
    assert!(!refused && said.starts_with("Session 2 works"), "{said}");
    assert_eq!(spawned(&backend), before + 1);
    let folder = backend.0.borrow()[before].cwd.clone();
    assert!(folder.ends_with("tidy-notes"), "{}", folder.display());

    let (listed, _) = call(cx, &agent, "session_list", &json!({}));
    let lines: Vec<&str> = listed.lines().skip(1).collect();
    assert!(
        lines[0].starts_with("1. New session (this one)"),
        "{listed}"
    );
    assert!(
        lines[1].starts_with("2. ") && lines[1].contains("works"),
        "{listed}"
    );

    assert_eq!(chats(cx, window).len(), 1, "its tab stays behind");
    let (said, refused) = call(cx, &agent, "session_show", &json!({"session": 2}));
    assert!(!refused, "{said}");
    assert_eq!(chats(cx, window).len(), 2);
    assert!(call(cx, &agent, "session_show", &json!({"session": 7})).1);

    // One an agent started starts no more.
    let other = tools(&backend, before);
    let (said, refused) = call(cx, &other, "session_start", &json!({"message": "Go on"}));
    assert!(refused, "{said}");
    assert_eq!(spawned(&backend), before + 1);
}
