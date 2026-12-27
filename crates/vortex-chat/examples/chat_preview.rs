//! Opens the chat panel on a scripted turn, to look at the design without
//! spending agent usage: `cargo run -p vortex-chat --example chat_preview`.
//! `VORTEX_PREVIEW_THEME=dark` picks the dark theme; `VORTEX_PREVIEW_PROMPT=1`
//! ends the turn on a permission prompt; `VORTEX_PREVIEW_LIMIT=1` reports a
//! reached usage limit.

use std::{
    path::PathBuf,
    rc::Rc,
    time::{Duration, SystemTime},
};

use gpui_kit::{
    AppContext as _, Bounds, WindowBounds, WindowOptions,
    component::{Theme, ThemeMode, ThemeRegistry},
    px, size,
};
use serde_json::json;
use vortex_accounts::Accounts;
use vortex_agent::{
    Account, AgentBackend, AgentEvent, BlockKey, Effort, Limited, ModelOption, PermissionMode,
    PermissionRequest, PromptTokens, Remember, Session, SessionCommand, SessionInfo, SessionSpec,
    SignIn, ToolCall, Usage, UsageWindow,
};
use vortex_chat::ChatView;

// A plain `data.rs` beside the example would be built as an example of its
// own.
#[path = "chat_preview/data.rs"]
mod data;

use data::{Settings, context, preview_commands};

const THEMES: &str = include_str!("../../../assets/themes/vortex.json");
const ROOT: &str = "/work/claude-cafe";

struct ScriptedBackend {
    prompt: bool,
    limited: bool,
}

impl AgentBackend for ScriptedBackend {
    fn name(&self) -> &'static str {
        "scripted"
    }

    fn spawn(&self, _: SessionSpec) -> anyhow::Result<Session> {
        let (events_tx, events) = async_channel::unbounded();
        let (commands, commands_rx) = async_channel::unbounded::<SessionCommand>();
        let script = script(self.prompt);
        Ok(Session {
            pid: None,
            events,
            commands,
            driver: Box::pin(play(script, usage(self.limited), events_tx, commands_rx)),
        })
    }

    fn sign_in(&self, _: Vec<(String, String)>) -> anyhow::Result<SignIn> {
        anyhow::bail!("the preview cannot sign in")
    }

    fn past_sessions(
        &self,
        _: &std::path::Path,
    ) -> vortex_agent::Pending<Vec<vortex_agent::PastSession>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn past_messages(
        &self,
        _: &std::path::Path,
        _: &str,
    ) -> vortex_agent::Pending<Vec<vortex_agent::PastMessage>> {
        Box::pin(async { anyhow::bail!("the preview stores no conversations") })
    }
}

/// Plays the turn on the first message and answers the composer's requests
/// the way the CLI does. The turn never ends, so it stays "running".
async fn play(
    script: Vec<AgentEvent>,
    usage: Usage,
    events: async_channel::Sender<AgentEvent>,
    commands: async_channel::Receiver<SessionCommand>,
) {
    let _ = events.send(ready()).await;
    let mut script = Some(script);
    let mut settings = Settings::default();
    while let Ok(command) = commands.recv().await {
        let replies = match command {
            SessionCommand::Send(_) => script.take().unwrap_or_default(),
            SessionCommand::RefreshContext => vec![AgentEvent::ContextUsage(context())],
            SessionCommand::SetMode(mode) => vec![AgentEvent::ModeChanged(mode)],
            SessionCommand::SetModel(model) => vec![AgentEvent::ModelChanged(model)],
            SessionCommand::RefreshUsage => vec![AgentEvent::Usage(usage)],
            SessionCommand::Permission { .. } | SessionCommand::Interrupt => Vec::new(),
            command => settings.reply(command),
        };
        for event in replies {
            let _ = events.send(event).await;
        }
    }
}

fn ready() -> AgentEvent {
    let option = |id: &str, resolved: &str, name: &str, description: &str| ModelOption {
        fast: false,
        id: id.into(),
        resolved: resolved.into(),
        name: name.into(),
        description: description.into(),
        efforts: vec![
            Effort::Low,
            Effort::Medium,
            Effort::High,
            Effort::Xhigh,
            Effort::Max,
        ],
    };
    AgentEvent::Ready(SessionInfo {
        models: vec![
            option(
                "default",
                "claude-opus-5-5",
                "Default (recommended)",
                "Opus 5.5 · Best for everyday, complex tasks",
            ),
            option(
                "sonnet",
                "claude-sonnet-5-5",
                "Sonnet 5.5",
                "Fast and capable",
            ),
            option(
                "haiku",
                "claude-haiku-5-5",
                "Haiku 5.5",
                "Fastest for quick answers",
            ),
        ],
        mode: PermissionMode::AskBeforeEdits,
        account: Some(Account {
            email: "dev@example.com".into(),
            organization: "Example Org".into(),
            plan: "Claude Max".into(),
        }),
        signed_out: false,
        commands: preview_commands(),
        ..SessionInfo::default()
    })
}

/// A second account beside the default one, kept out of the user's list.
fn preview_accounts() -> Accounts {
    let mut accounts = Accounts::empty(std::env::temp_dir().join("vortex-chat-preview"));
    let _ = accounts.add(vortex_accounts::Account {
        id: "account-preview".into(),
        email: "second@example.com".into(),
        plan: "Claude Max".into(),
        agent: "claude".into(),
    });
    accounts
}

fn usage(limited: bool) -> Usage {
    let now = SystemTime::now();
    let hours = |count: u64| Some(now + Duration::from_secs(count * 3600));
    Usage {
        session: Some(UsageWindow {
            percent: if limited { 100 } else { 62 },
            resets_at: hours(2),
        }),
        weekly: Some(UsageWindow {
            percent: 31,
            resets_at: hours(80),
        }),
        limited: limited.then(|| Limited { until: hours(2) }),
        ..Usage::default()
    }
}

fn block(index: u64) -> BlockKey {
    BlockKey {
        message_id: "m1".into(),
        index,
    }
}

fn tool(id: &str, name: &str, input: serde_json::Value) -> AgentEvent {
    AgentEvent::ToolCall(ToolCall {
        id: id.into(),
        parent: None,
        name: name.into(),
        input,
    })
}

fn result(id: &str, output: &str) -> AgentEvent {
    AgentEvent::ToolResult {
        id: id.into(),
        output: output.into(),
        pictures: Vec::new(),
        is_error: false,
        patch: Vec::new(),
    }
}

/// An Edit's result, with the patch the CLI reports.
fn edited(id: &str) -> AgentEvent {
    AgentEvent::ToolResult {
        id: id.into(),
        output: "The file has been updated successfully.".into(),
        pictures: Vec::new(),
        is_error: false,
        patch: vec![edit_patch()],
    }
}

/// What the CLI reports the Edit changed, with the lines around it.
fn edit_patch() -> vortex_agent::Hunk {
    let lines = [
        " export function formatDate(date: Date, locale: string): string {",
        "   if (Number.isNaN(date.getTime())) return '';",
        "-  return date.toLocaleDateString();",
        "+  return date.toLocaleDateString(locale, {",
        "+    timeZone: 'UTC',",
        "+  });",
        " }",
        " ",
        " export function translateKey(key: string): string {",
    ];
    vortex_agent::Hunk {
        old_start: 118,
        new_start: 118,
        lines: lines.map(str::to_owned).to_vec(),
    }
}

/// The turn starting, its first request mostly read from the prompt cache.
fn opening() -> Vec<AgentEvent> {
    vec![
        AgentEvent::Started {
            session_id: "preview".into(),
            model: "claude-opus-5-5".into(),
            cli_version: None,
        },
        AgentEvent::PromptTokens(PromptTokens {
            cached: 38_520,
            written: 6_662,
            uncached: 2,
            kept_for: Some(std::time::Duration::from_hours(1)),
        }),
    ]
}

fn script(prompt: bool) -> Vec<AgentEvent> {
    let file = format!("{ROOT}/src/utils/localization.ts");
    let test = format!("{ROOT}/src/test/localization.test.ts");
    let read_output = "line\n".repeat(256);
    let mut events = opening();
    events.extend([
        AgentEvent::ThinkingDelta {
            block: block(0),
            text: "The user wants tests for the localization helpers.".into(),
        },
        AgentEvent::TextDelta {
            block: block(1),
            text: "Sure, let me take a look at the file:".into(),
        },
        tool("t1", "Read", json!({ "file_path": file })),
        result("t1", &read_output),
    ]);
    events.extend(data::subagent(ROOT));
    events.extend([
        tool(
            "t2",
            "Write",
            json!({ "file_path": test, "content": "import { formatDate, translateKey } from '../utils/localization';\n\ndescribe('LocalizationUtil', () => {\n  describe('formatDate', () => {\n    it('formats a date', () => {\n      expect(formatDate(new Date(0), 'en')).toBe('1/1/1970');\n    });\n  });\n});" }),
        ),
        result("t2", "File created successfully"),
        tool(
            "t3",
            "Bash",
            json!({ "command": "npm test -- localization" }),
        ),
        result(
            "t3",
            "> claude-cafe@1.0.0 test\n> vitest run localization\n\n ✓ src/test/localization.test.ts (1 test) 4ms\n\n Test Files  1 passed (1)\n      Tests  1 passed (1)",
        ),
        AgentEvent::TextDelta {
            block: block(2),
            text: "The tests pass. I'll also tighten the **date format** in `formatDate`:".into(),
        },
        tool(
            "t4",
            "Edit",
            json!({ "file_path": file, "old_string": "  return date.toLocaleDateString();", "new_string": "  return date.toLocaleDateString(locale, {\n    timeZone: 'UTC',\n  });" }),
        ),
        edited("t4"),
    ]);
    if prompt {
        events.push(AgentEvent::PermissionRequest(PermissionRequest {
            subagent: None,
            id: "p1".into(),
            tool: "Bash".into(),
            input: json!({ "command": "npm test -- formatDate" }),
            description: Some("Run the date formatting tests".into()),
            remember: Some(Remember::Rules(vec!["Bash(npm test:*)".into()])),
            questions: Vec::new(),
        }));
    }
    events
}

fn main() {
    let dark = std::env::var("VORTEX_PREVIEW_THEME").is_ok_and(|theme| theme == "dark");
    let prompt = std::env::var("VORTEX_PREVIEW_PROMPT").is_ok();
    let limited = std::env::var("VORTEX_PREVIEW_LIMIT").is_ok();
    gpui_kit::application()
        .with_assets(vortex_chat::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(THEMES) {
                log_error(&format!("themes: {error:#}"));
            }
            let themes = ThemeRegistry::global(cx).themes().clone();
            Theme::update(cx, |theme| {
                if let Some(light) = themes.get("Vortex Light") {
                    theme.light_theme = light.clone();
                }
                if let Some(dark) = themes.get("Vortex Dark") {
                    theme.dark_theme = dark.clone();
                }
            });
            Theme::change(
                if dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                None,
                cx,
            );
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(560.), px(860.)),
                    cx,
                ))),
                ..Default::default()
            };
            let opened = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| {
                    let backend: Rc<dyn AgentBackend> =
                        Rc::new(ScriptedBackend { prompt, limited });
                    let accounts = cx.new(|_| preview_accounts());
                    let mut view =
                        ChatView::new(backend, accounts, PathBuf::from(ROOT), window, cx);
                    view.submit(
                        "can you add tests for the localization utils?".into(),
                        window,
                        cx,
                    );
                    view
                })
            });
            if let Err(error) = opened {
                log_error(&format!("cannot open the preview window: {error:#}"));
                cx.quit();
            }
            // Started from a terminal, the window opens behind it, and macOS
            // stops drawing a covered window after its first frame.
            cx.activate(true);
        });
}

fn log_error(message: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "{message}");
}
