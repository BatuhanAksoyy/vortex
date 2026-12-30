//! Vortex's windows, as editors have them: a start reopens the ones left open,
//! each where it was with its chats; a new one ("New window") starts on the
//! folders to choose from, recent ones first. Vortex quits when its last
//! window closes.

use std::{path::PathBuf, rc::Rc, sync::Arc};

use async_channel::Receiver;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Global, Task, WeakEntity,
    WindowBounds, WindowOptions, component::TitleBar, px, size,
};
use vortex_accounts::Accounts;
use vortex_agent_acp::{AcpBackend, AcpCli, Agent};
use vortex_agent_claude::{ClaudeBackend, ClaudeCli};
use vortex_agent_codex::{CodexBackend, CodexCli};
use vortex_bridge::{Instance, Start};
use vortex_chat::Backends;

use crate::{
    cli_version::CliVersion,
    commands::ActiveWorkspace,
    kept_windows::{FIRST, KeptWindows, Place},
    programs::Programs,
    workspace::Workspace,
};

mod sessions;

pub(crate) use sessions::{
    give_session, is_shown, open_with_session, others, show_chat, show_conversation,
    showing_elsewhere,
};

/// What every window shares.
struct Windows {
    accounts: Entity<Accounts>,
    /// Where Vortex keeps its data; `None` keeps none.
    data_dir: Option<PathBuf>,
}

impl Global for Windows {}

/// The windows that are open.
#[derive(Default)]
struct OpenWindows(Vec<(AnyWindowHandle, WeakEntity<Workspace>)>);

impl Global for OpenWindows {}

/// What a window opens with.
struct Opening {
    start: Start,
    /// The key it is kept under.
    key: String,
    /// Where it was; `None` for a new one.
    place: Option<Place>,
    /// What changed since the last run, which a notice's button shows.
    notes: Option<String>,
}

/// Set once Vortex quits, so the windows it closes then stay kept.
struct Quitting;

impl Global for Quitting {}

/// Opens the windows left at the last quit, each with its chats where it was;
/// what `start` asks for is opened in the first of them.
pub fn open_first(
    start: Start,
    accounts: Entity<Accounts>,
    data_dir: Option<PathBuf>,
    cx: &mut App,
) {
    if let Some(dir) = &data_dir {
        cx.set_global(vortex_chat::LastModels::load(dir.join("models.json")));
        cx.set_global(vortex_chat::Drafts::load(dir.join("drafts.json")));
    }
    let mut notes = data_dir.as_deref().and_then(whats_new);
    let kept = data_dir.as_deref().map_or_default(kept_windows);
    cx.set_global(Windows { accounts, data_dir });
    cx.on_app_quit(|cx| {
        cx.set_global(Quitting);
        async {}
    })
    .detach();
    let mut kept: Vec<_> = kept
        .into_iter()
        .map(|(key, place)| (key, Some(place)))
        .collect();
    if kept.is_empty() {
        kept.push((FIRST.to_owned(), None));
    }
    let first = kept.remove(0);
    let mut opened = false;
    for (key, place) in kept {
        let opening = Opening {
            start: Start::default(),
            key,
            place,
            notes: None,
        };
        opened |= open(opening, cx);
    }
    // Last, so it is the one in front.
    let (key, place) = first;
    let opening = Opening {
        start,
        key,
        place,
        notes: notes.take(),
    };
    if !open(opening, cx) && !opened {
        cx.quit();
    }
}

fn kept_windows(dir: &std::path::Path) -> std::collections::BTreeMap<String, Place> {
    KeptWindows::beside(&dir.join("layouts.json")).load()
}

/// What changed since the Vortex that last ran with the data in `dir`.
fn whats_new(dir: &std::path::Path) -> Option<String> {
    // A Vortex that has run kept its layout there; before the version was
    // kept too, that tells one from a first run.
    let ran_before = dir.join("layouts.json").exists();
    vortex_update::whats_new::since_last_run(dir, ran_before)
        .inspect_err(|error| log::warn!("cannot keep the version that ran: {error:#}"))
        .ok()
        .flatten()
}

/// Second starts of Vortex, which come here while this is kept.
struct Starts {
    _instance: Instance,
    _hearing: Task<()>,
}

impl Global for Starts {}

/// Answers second starts of Vortex: one with a folder shows it, one without
/// brings the window last worked in to the front.
pub fn hear_starts(instance: Instance, starts: Receiver<Start>, cx: &mut App) {
    let hearing = cx.spawn(async move |cx| {
        while let Ok(start) = starts.recv().await {
            cx.update(|cx| show_start(start, cx));
        }
    });
    cx.set_global(Starts {
        _instance: instance,
        _hearing: hearing,
    });
}

/// Lets the next start of Vortex open windows of its own, as an update does
/// before this one has ended.
pub(crate) fn stop_hearing_starts(cx: &mut App) {
    if cx.has_global::<Starts>() {
        cx.remove_global::<Starts>();
    }
}

fn show_start(start: Start, cx: &mut App) {
    let active = cx.try_global::<ActiveWorkspace>().map(|it| it.window);
    let file = start.file.clone();
    let showing = start.folder.as_deref().and_then(|folder| {
        let open = &cx.try_global::<OpenWindows>()?.0;
        let shows = |workspace: &WeakEntity<Workspace>| {
            let workspace = workspace.upgrade();
            let shown = workspace.as_ref().and_then(|it| it.read(cx).shown_folder());
            // A file of what a window shows opens there, wherever the
            // repository it is in begins.
            let holds = |shown| file.as_ref().is_some_and(|file| file.starts_with(shown));
            shown.is_some_and(|shown| shown == folder || holds(shown))
        };
        open.iter().find(|(_, workspace)| shows(workspace)).cloned()
    });
    if let (Some(file), Some((window, workspace))) = (&file, &showing) {
        let _ = window.update(cx, |_, window, cx| {
            workspace.update(cx, |it, cx| it.open_absolute(file.clone(), window, cx))
        });
    }
    let showing = showing.map(|(window, _)| window);
    let window = match (showing, &start.folder) {
        (None, Some(_)) => return open_in_new(start, cx),
        (showing, _) => showing.or_else(|| to_ask_in(active, cx)),
    };
    cx.activate(true);
    if let Some(window) = window {
        let _ = window.update(cx, |_, window, _| window.activate_window());
    }
}

/// Opens another window on the folders to choose from.
pub fn open_another(cx: &mut App) {
    open_in_new(Start::default(), cx);
}

fn open_in_new(start: Start, cx: &mut App) {
    let shared = cx.try_global::<Windows>();
    let data_dir = shared.and_then(|shared| shared.data_dir.clone());
    let key = data_dir.map_or_else(String::new, |dir| {
        KeptWindows::beside(&dir.join("layouts.json")).unused_key()
    });
    let opening = Opening {
        start,
        key,
        place: None,
        notes: None,
    };
    open(opening, cx);
}

fn open(opening: Opening, cx: &mut App) -> bool {
    let Some(shared) = cx.try_global::<Windows>() else {
        return false;
    };
    let (accounts, data_dir) = (shared.accounts.clone(), shared.data_dir.clone());
    let options = options(opening.place.as_ref(), cx);
    let programs = crate::programs::programs(cx);
    let Opening {
        start, key, notes, ..
    } = opening;
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        let backends = backends(&programs);
        let backend = backends.get("claude");
        let Programs {
            claude,
            codex,
            opencode,
            antigravity,
            ..
        } = programs;
        let claude_cli = Arc::new(ClaudeCli::new(claude));
        let claude_version = cx.new(|cx| CliVersion::new(claude_cli, cx));
        let codex_cli = Arc::new(CodexCli::new(codex));
        let codex_version = cx.new(|cx| CliVersion::new(codex_cli, cx));
        let opencode_cli = Arc::new(AcpCli::new(Agent::OpenCode, opencode));
        let opencode_version = cx.new(|cx| CliVersion::new(opencode_cli, cx));
        let antigravity_cli = Arc::new(AcpCli::new(Agent::Antigravity, antigravity));
        let antigravity_version = cx.new(|cx| CliVersion::new(antigravity_cli, cx));
        // Deferred: the notice needs the window's Root, made once this returns.
        if let Some(notes) = notes {
            window.defer(cx, move |window, cx| {
                crate::whats_new::announce(notes, window, cx);
            });
        }
        cx.new(|cx| {
            let mut workspace = Workspace::new(start.folder, backend, accounts, window, cx)
                .offering(backends)
                .showing_cli_version("claude", claude_version, window, cx)
                .showing_cli_version("codex", codex_version, window, cx)
                .showing_cli_version("opencode", opencode_version, window, cx)
                .showing_cli_version("antigravity", antigravity_version, window, cx)
                .showing_file(start.file, window, cx);
            if let Some(home) = std::env::home_dir() {
                workspace = workspace.chatting_by_default_in(home.join("Vortex"));
            }
            let Some(dir) = data_dir else {
                return workspace;
            };
            workspace.keeping_window(&dir.join("layouts.json"), key, window, cx)
        })
    });
    if let Err(error) = &opened {
        log::error!("cannot open a Vortex window: {error:#}");
    }
    opened.is_ok()
}

/// Every harness Vortex runs, Claude Code first.
fn backends(programs: &Programs) -> Backends {
    let claude = ClaudeBackend::new(programs.claude.clone())
        .with_chrome(programs.claude_in_chrome.clone())
        .with_subagent_model(programs.claude_subagent_model.clone());
    let acp = |agent, program: &vortex_agent::Program| -> Rc<dyn vortex_agent::AgentBackend> {
        Rc::new(AcpBackend::new(agent, program.clone()))
    };
    let others = vec![
        Rc::new(CodexBackend::new(programs.codex.clone())),
        acp(Agent::OpenCode, &programs.opencode),
        acp(Agent::Antigravity, &programs.antigravity),
    ];
    Backends::new(Rc::new(claude), others)
}

/// Where `place` says, on its display while that is still there; a window
/// never placed, or one whose display is gone, is centred.
fn options(place: Option<&Place>, cx: &App) -> WindowOptions {
    let display = place.and_then(Place::display).and_then(|kept| {
        let mut displays = cx.displays().into_iter();
        displays.find(|display| display.uuid().is_ok_and(|uuid| uuid.to_string() == kept))
    });
    let there = place.filter(|place| place.display().is_none() || display.is_some());
    let bounds = there.map_or_else(
        || WindowBounds::Windowed(Bounds::centered(None, size(px(1440.), px(900.)), cx)),
        Place::bounds,
    );
    WindowOptions {
        window_bounds: Some(bounds),
        display_id: display.map(|display| display.id()),
        window_min_size: Some(size(px(640.), px(400.))),
        #[cfg(target_os = "linux")]
        window_decorations: Some(gpui_kit::WindowDecorations::Client),
        ..TitleBar::window_options()
    }
}

/// Whether the window being released was closed by the user while Vortex
/// goes on: others are still open, and it is not quitting.
pub(crate) fn closed_by_the_user(cx: &App) -> bool {
    let others = cx
        .try_global::<OpenWindows>()
        .is_some_and(|open| !open.0.is_empty());
    others && !cx.has_global::<Quitting>()
}

/// A window to ask the user something in: `preferred` while it is open, or
/// else the last one opened.
pub(crate) fn to_ask_in(preferred: Option<AnyWindowHandle>, cx: &App) -> Option<AnyWindowHandle> {
    let open = &cx.try_global::<OpenWindows>()?.0;
    let mut handles = open.iter().map(|(handle, _)| *handle);
    let still = preferred.filter(|window| handles.clone().any(|open| open == *window));
    still.or_else(|| handles.next_back())
}

/// The workspaces open in `window`, or in every one.
pub(crate) fn workspaces(
    window: Option<AnyWindowHandle>,
    cx: &App,
) -> impl Iterator<Item = Entity<Workspace>> {
    let open = cx.try_global::<OpenWindows>().into_iter();
    open.flat_map(|open| &open.0)
        .filter(move |(handle, _)| window.is_none_or(|window| window == *handle))
        .filter_map(|(_, workspace)| workspace.upgrade())
}

/// Counts `workspace`'s window as open until it is released, and makes it
/// the one commands act on.
pub(crate) fn track(window: &gpui_kit::Window, cx: &mut Context<Workspace>) {
    make_active(window, cx);
    let (handle, workspace) = (window.window_handle(), cx.entity().downgrade());
    let id = cx.entity_id();
    let open = cx.default_global::<OpenWindows>();
    open.0.push((handle, workspace));
    cx.on_release(move |_, cx| {
        let open = cx.default_global::<OpenWindows>();
        open.0.retain(|(_, other)| other.entity_id() != id);
        if open.0.is_empty() {
            cx.quit();
        }
    })
    .detach();
}

/// Commands act on the window the user works in.
pub(crate) fn make_active(window: &gpui_kit::Window, cx: &mut Context<Workspace>) {
    let workspace = cx.entity().downgrade();
    cx.set_global(ActiveWorkspace {
        window: window.window_handle(),
        workspace,
    });
}

/// Whether the workspace of `cx` is the one the user works in, whose project
/// and chat the app-wide settings and color follow. With that window closed
/// and no other activated yet, any is.
pub(crate) fn is_front(cx: &Context<Workspace>) -> bool {
    cx.try_global::<ActiveWorkspace>()
        .and_then(|active| active.workspace.upgrade())
        .is_none_or(|active| active.entity_id() == cx.entity_id())
}
