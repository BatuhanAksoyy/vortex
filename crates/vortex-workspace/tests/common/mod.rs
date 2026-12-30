//! A workspace window over a backend with three stored conversations.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime},
};

use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, TestAppContext, WindowBounds, WindowOptions, px, size,
};
use serde_json::Value;
use vortex_accounts::Accounts;
use vortex_agent::{
    AgentBackend, Deletion, FoundSession, Lifespan, PastMessage, PastSession, Pending, Session,
    SessionSpec, SignIn,
};
use vortex_workspace::Workspace;

/// Hands out three stored conversations and records each process start, and
/// what it was told to delete or set, and counts the processes that ended.
#[derive(Clone, Default)]
pub struct Stored(
    pub Rc<RefCell<Vec<SessionSpec>>>,
    pub Arc<Mutex<Vec<String>>>,
    pub Arc<AtomicUsize>,
);

/// A folder of this name has one conversation of its own, `s-tree`.
pub const WORKTREE: &str = "kept-tree";

impl AgentBackend for Stored {
    fn name(&self) -> &'static str {
        "claude"
    }

    fn spawn(&self, spec: SessionSpec) -> anyhow::Result<Session> {
        self.0.borrow_mut().push(spec);
        let (events_tx, events) = async_channel::unbounded();
        let (commands, commands_rx) = async_channel::unbounded();
        Ok(Session {
            pid: None,
            events,
            commands,
            driver: Box::pin(hold(events_tx, commands_rx, self.2.clone())),
        })
    }

    fn sign_in(&self, _: Vec<(String, String)>) -> anyhow::Result<SignIn> {
        anyhow::bail!("no sign-in in workspace tests")
    }

    fn past_sessions(&self, folder: &Path) -> Pending<Vec<PastSession>> {
        let now = SystemTime::now();
        if folder.ends_with(WORKTREE) {
            let held = vec![session("s-tree", "Retry with backoff", now)];
            return Box::pin(async move { Ok(held) });
        }
        Box::pin(async move {
            Ok(vec![
                session("s-new", "Fix the build", now - Duration::from_mins(2)),
                session("s-old", "Plan the release", now - Duration::from_hours(72)),
                // Named by the CLI, not after its first message.
                session("s-named", "Ship v2", now - Duration::from_hours(76)),
                PastSession {
                    open_elsewhere: true,
                    ..session("s-busy", "Review the PR", now - Duration::from_hours(80))
                },
            ])
        })
    }

    fn search_sessions(&self, folder: &Path, words: &str) -> Pending<Vec<FoundSession>> {
        const SAID: &str = "Then retry the queue once more";
        let found = SAID.to_lowercase().contains(words) && !folder.ends_with(WORKTREE);
        let found = found.then(|| FoundSession {
            id: "s-old".to_owned(),
            snippet: SAID.to_owned(),
        });
        Box::pin(async move { Ok(found.into_iter().collect()) })
    }

    fn delete_session(&self, _: &Path, id: &str) -> Option<Deletion> {
        let (told, id) = (self.1.clone(), id.to_owned());
        Some(Deletion::ForGood(Box::pin(async move {
            told.lock().expect("told").push(format!("delete {id}"));
            Ok(())
        })))
    }

    fn session_lifespan(&self, _: &Path) -> Pending<Option<Lifespan>> {
        let keeps = Lifespan {
            days: 5,
            setting: Some("cleanupPeriodDays".to_owned()),
        };
        Box::pin(async move { Ok(Some(keeps)) })
    }

    fn set_harness_setting(&self, _: &Path, key: String, value: Option<Value>) -> Pending<()> {
        let told = self.1.clone();
        Box::pin(async move {
            let value = value.unwrap_or_default();
            told.lock().expect("told").push(format!("{key} {value}"));
            Ok(())
        })
    }

    fn past_messages(&self, _: &Path, id: &str) -> Pending<Vec<PastMessage>> {
        let title = match id {
            "s-new" => "Fix the build",
            "s-busy" => "Review the PR",
            "s-named" => "Start the work on the next version",
            _ => "Plan the release",
        };
        Box::pin(async move { Ok(vec![PastMessage::User(title.into())]) })
    }
}

/// Holds both test ends open for the session's length, and switches modes
/// as the agent does when asked.
async fn hold(
    events: async_channel::Sender<vortex_agent::AgentEvent>,
    commands: async_channel::Receiver<vortex_agent::SessionCommand>,
    ended: Arc<AtomicUsize>,
) {
    while let Ok(command) = commands.recv().await {
        match command {
            vortex_agent::SessionCommand::SetMode(mode) => {
                let _ = events
                    .send(vortex_agent::AgentEvent::ModeChanged(mode))
                    .await;
            }
            // A message `id:NAME` is answered as a conversation stored under
            // that id starting, as a new one does on its first message.
            vortex_agent::SessionCommand::Send(message) => {
                if let Some(id) = message.text.strip_prefix("id:") {
                    let started = vortex_agent::AgentEvent::Started {
                        session_id: id.to_owned(),
                        model: "test".to_owned(),
                        cli_version: None,
                    };
                    let _ = events.send(started).await;
                }
                // A message `done` ends the turn it starts.
                if message.text == "done" {
                    let ended = vortex_agent::TurnOutcome::Completed;
                    let ended = vortex_agent::AgentEvent::TurnEnded(ended);
                    let _ = events.send(ended).await;
                }
                // A message `ask:ID` is answered by asking for leave.
                if let Some(id) = message.text.strip_prefix("ask:") {
                    let request = vortex_agent::PermissionRequest {
                        subagent: None,
                        id: id.to_owned(),
                        tool: "Bash".to_owned(),
                        input: serde_json::json!({ "command": "ls" }),
                        description: None,
                        remember: None,
                        questions: Vec::new(),
                    };
                    let asked = vortex_agent::AgentEvent::PermissionRequest(request);
                    let _ = events.send(asked).await;
                }
            }
            _ => {}
        }
    }
    ended.fetch_add(1, Ordering::Relaxed);
}

/// No added accounts: chats run with the usual sign-in.
pub fn no_accounts() -> Accounts {
    Accounts::empty(std::env::temp_dir().join("vortex-session-tests"))
}

fn session(id: &str, title: &str, updated_at: SystemTime) -> PastSession {
    PastSession {
        id: id.into(),
        title: title.into(),
        updated_at,
        open_elsewhere: false,
        agent: "claude",
    }
}

/// A Vortex window started in `folder`, if given, that keeps its chat layout
/// in `layouts`.
pub fn open_in(
    cx: &mut TestAppContext,
    backend: impl AgentBackend + 'static,
    layouts: Option<PathBuf>,
    accounts: Accounts,
    folder: Option<PathBuf>,
) -> AnyWindowHandle {
    open_with(
        cx,
        backend,
        accounts,
        folder,
        move |workspace| match layouts {
            Some(path) => workspace.keeping_layouts_in(path),
            None => workspace,
        },
    )
}

/// A Vortex window started in `folder`, if given, made as `build` makes it.
/// Windows opened before belong to an earlier run, which ended.
pub fn open_with(
    cx: &mut TestAppContext,
    backend: impl AgentBackend + 'static,
    accounts: Accounts,
    folder: Option<PathBuf>,
    build: impl FnOnce(Workspace) -> Workspace + 'static,
) -> AnyWindowHandle {
    for earlier in cx.windows() {
        let _ = cx.update_window(earlier, |_, window, _| window.remove_window());
    }
    cx.run_until_parked();
    cx.update(gpui_kit::init);
    cx.update(vortex_workspace::init);
    open_another(cx, backend, accounts, folder, build)
}

/// As `open_with`, beside the windows already open.
pub fn open_another(
    cx: &mut TestAppContext,
    backend: impl AgentBackend + 'static,
    accounts: Accounts,
    folder: Option<PathBuf>,
    build: impl FnOnce(Workspace) -> Workspace + 'static,
) -> AnyWindowHandle {
    let (window, _) = cx.update(|cx| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                gpui_kit::Point::default(),
                size(px(1280.), px(800.)),
            ))),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            let accounts = cx.new(|_| accounts);
            cx.new(|cx| {
                build(Workspace::new(
                    folder,
                    Rc::new(backend),
                    accounts,
                    window,
                    cx,
                ))
            })
        })
        .expect("open test window")
    });
    cx.run_until_parked();
    window
}

pub fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.update_window(window, |_, window, cx| window.click(id, cx))
        .expect("window");
    cx.run_until_parked();
}

pub fn labels(cx: &mut TestAppContext, window: AnyWindowHandle, label: &'static str) -> usize {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all_by_label(label).len()
    })
    .expect("window")
}

pub fn spawned(backend: &Stored) -> usize {
    backend.0.borrow().len()
}

pub fn chats(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
) -> Vec<gpui_kit::Bounds<gpui_kit::Pixels>> {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window
            .find_all("chat")
            .iter()
            .map(gpui_kit::test::ElementSnapshot::bounds)
            .collect()
    })
    .expect("window")
}

/// Opens `id` from the conversations page of the chat whose name is
/// rightmost, the one split off last.
pub fn pick(cx: &mut TestAppContext, window: AnyWindowHandle, id: &str) {
    let title = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let titles = window.find_all("chat-title");
            let rightmost = titles
                .iter()
                .max_by(|a, b| {
                    f32::from(a.bounds().origin.x).total_cmp(&f32::from(b.bounds().origin.x))
                })
                .expect("a chat");
            rightmost.bounds().center()
        })
        .expect("window");
    cx.update_window(window, |_, window, cx| window.drag(title, title, cx))
        .expect("window");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.click(
            gpui_kit::ElementId::Name(format!("conversation-{id}").into()),
            cx,
        );
    })
    .expect("window");
    cx.run_until_parked();
}
