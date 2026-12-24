use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use browsers::Slot;
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, EntityId, FocusHandle, Focusable, Subscription, Task, Window,
    component::{ActiveTheme, dock::DockArea, h_flex, v_flex},
};
use vortex_accounts::Accounts;
use vortex_agent::AgentBackend;
use vortex_chat::{Backends, ProcessMeter, ProcessMeterEvent, Processes, ProcessesDialog};

use crate::{
    browser::BrowserTabs,
    chat_panel::ChatPanel,
    cli_version::{CliVersion, CliVersionEvent},
    config,
    project::Project,
    project_picker::ProjectPicker,
    recent_projects::RecentProjects,
    saved_layout::{LayoutFile, Pane},
    settings_page::SettingsPage,
    shortcuts_page::ShortcutsPage,
    side_panel::SidePanel,
    terminal::TerminalTabs,
};

mod actions;
mod activity_bar;
mod agent_check;
mod agent_tools;
mod asides;
mod body;
mod browser_window;
mod browsers;
mod chat_look;
mod chats;
mod cli_update;
mod closing;
mod config_watch;
mod conversations;
mod files_focus;
mod kept;
mod key_tools;
mod layout;
mod processes;
mod projects;
mod remote_follow;
mod session_commands;
mod settings;
mod settings_tools;
mod shortcuts;
mod side;
mod starting;
mod switcher;
mod tabs;
mod terminals;
mod update_offer;
mod worktrees;

pub(crate) use chat_look::apply as apply_chat_look;
pub(crate) use closing::quit;

const CONFIG_DEBOUNCE: Duration = Duration::from_millis(150);

pub struct Workspace {
    /// The folder Vortex was started in, until its session opens.
    first_folder: Option<PathBuf>,
    /// Every folder a session was opened in.
    projects: Vec<(Entity<Project>, Subscription)>,
    /// The folder the side panel shows: the active session's.
    shown_root: Option<PathBuf>,
    recent: RecentProjects,
    /// The folders to choose from while no session is open.
    start_page: Option<(Entity<ProjectPicker>, Subscription)>,
    /// Starts the agent behind the chat; injected so tests run no real CLI.
    /// The harnesses chats run on, the default one first.
    backends: Backends,
    accounts: Entity<Accounts>,
    /// What every agent's processes use, in the status bar.
    process_meter: Entity<ProcessMeter>,
    /// Each harness's CLI version; the active chat's shows in the status
    /// bar. None in tests, which run no real CLI.
    cli_versions: Vec<cli_update::ShownVersion>,
    side_panel: SidePanel,
    /// The sessions' browsers, by chat.
    browsers: Vec<(EntityId, Entity<BrowserTabs>)>,
    browser_windows: browser_window::BrowserWindows,
    /// The sessions' terminals, by chat.
    terminals: Vec<(EntityId, Entity<TerminalTabs>)>,
    /// Whether each shown chat has its terminal under it.
    terminal_split: terminals::TerminalSplit,
    /// Where Vortex keeps its data: the browsers' profile, and what chats keep
    /// of a conversation that the agent does not store; `None` keeps none,
    /// and runs no browser or shell, as in tests.
    data_dir: Option<PathBuf>,
    /// Where a chat works when the user picks no folder; made when first
    /// used. `None` offers no such chat.
    default_folder: Option<PathBuf>,
    agent_tools: Option<agent_tools::AgentTools>,
    /// Whether the side panel fills the window while open; not kept across restarts.
    side_maximized: bool,
    /// Where the side panel's state is kept.
    side_panel_file: Option<PathBuf>,
    side_panel_save: Option<Task<()>>,
    /// The chats, as tabs in groups the user can split.
    dock: Entity<DockArea>,
    chats: Vec<chats::ChatTab>,
    /// The chat the user last worked in.
    active_chat: Option<Entity<ChatPanel>>,
    /// Where the chat layout is kept; `None` keeps none.
    layouts: Option<LayoutFile>,
    /// How the window is opened again at the next start; `None` keeps it not.
    kept: Option<kept::Kept>,
    /// The kept layout, until its conversations are listed.
    pending_layout: Option<Pane>,
    /// The last reading of the agents' processes, which chats show.
    processes: Entity<Processes>,
    /// Reads the agents' processes while the window is open.
    _process_watch: Task<()>,
    /// Reads the repository while the Git page is in view.
    _git_watch: Task<()>,
    /// Every agent's processes over the whole window, while open.
    processes_page: Option<(Entity<ProcessesDialog>, Subscription)>,
    /// The settings page, shown over the panels and chats while open.
    settings_page: Option<(Entity<SettingsPage>, Subscription)>,
    /// What Tab goes round in while the settings or the shortcuts are open.
    dialog_focus: FocusHandle,
    shortcuts_page: Option<(Entity<ShortcutsPage>, Subscription)>,
    /// What the last reading of the settings found wrong with them.
    settings_problems: Vec<String>,
    /// Quick open or the command palette, alive while its dialog is open.
    picker: Option<gpui_kit::AnyWeakEntity>,
    focus_handle: FocusHandle,
    /// Dropping the task stops the watcher, so it is replaced, not detached,
    /// when another folder is opened.
    config_watch: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    /// Offers `backends` to the chats, in place of the one `new` took.
    #[must_use]
    pub fn offering(mut self, backends: Backends) -> Self {
        self.backends = backends;
        self
    }

    /// A window that opens a session in `folder`, if given.
    pub fn new(
        folder: Option<PathBuf>,
        backend: Rc<dyn AgentBackend>,
        accounts: Entity<Accounts>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::windows::track(window, cx);
        let processes = Processes::shared(cx);
        let meter = cx.new(|cx| ProcessMeter::all(processes.clone(), cx));
        let dock = chats::new_dock(window, cx);
        let mut subscriptions = vec![
            cx.subscribe_in(&meter, window, |this, _, event, window, cx| match event {
                ProcessMeterEvent::Open => this.open_processes(window, cx),
            }),
            Self::watch_dock(&dock, window, cx),
        ];
        subscriptions.extend(Self::watch_window(window, cx));
        window.on_window_should_close(cx, closing::may_close);
        // Their browsers go with the window that owns their chats.
        cx.on_release(|this, cx| this.browser_windows.close_all(cx))
            .detach();
        subscriptions.extend(Self::follow_updates(window, cx));
        subscriptions.extend(Self::follow_remote(window, cx));
        // Deferred: notifications need the window's Root, which exists only
        // after this constructor returns, and the chats wait for
        // `keeping_layouts_in`.
        cx.defer_in(window, Self::start_chats);
        Self {
            first_folder: folder,
            projects: Vec::new(),
            shown_root: None,
            recent: RecentProjects::default(),
            start_page: None,
            backends: Backends::new(backend, Vec::new()),
            accounts,
            process_meter: meter,
            cli_versions: Vec::new(),
            side_panel: SidePanel::default(),
            browsers: Vec::new(),
            browser_windows: browser_window::BrowserWindows::default(),
            terminals: Vec::new(),
            terminal_split: terminals::TerminalSplit::default(),
            data_dir: None,
            default_folder: None,
            agent_tools: None,
            side_maximized: false,
            side_panel_file: None,
            side_panel_save: None,
            dock,
            chats: Vec::new(),
            active_chat: None,
            layouts: None,
            kept: None,
            pending_layout: None,
            processes,
            _process_watch: Self::watch_processes(cx),
            _git_watch: Self::watch_git(cx),
            processes_page: None,
            settings_page: None,
            dialog_focus: cx.focus_handle(),
            shortcuts_page: None,
            settings_problems: Vec::new(),
            picker: None,
            focus_handle: cx.focus_handle(),
            config_watch: None,
            _subscriptions: subscriptions,
        }
    }

    /// Follows the window coming to the front and the system's appearance.
    fn watch_window(window: &mut Window, cx: &mut Context<Self>) -> [Subscription; 2] {
        [
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    crate::windows::make_active(window, cx);
                    this.sync_brand(cx);
                    this.follow_settings(window, cx);
                    this.refresh_project(window, cx);
                }
            }),
            cx.observe_window_appearance(window, |_, window, cx| {
                if config::settings(cx).theme.mode == vortex_settings::ThemeMode::System {
                    gpui_kit::component::Theme::sync_system_appearance(Some(window), cx);
                }
            }),
        ]
    }

    /// Keeps the chat layout in the file at `path`, to reopen it on the next
    /// start, and the recent projects, side panel and browser data beside it.
    /// Offers a chat in `folder`, made when first used, to the user who
    /// has no project folder to pick.
    #[must_use]
    pub fn chatting_by_default_in(mut self, folder: PathBuf) -> Self {
        self.default_folder = Some(folder);
        self
    }

    #[must_use]
    pub fn keeping_layouts_in(self, path: PathBuf) -> Self {
        self.keeping_layouts_under(path, crate::kept_windows::FIRST)
    }

    fn keeping_layouts_under(self, path: PathBuf, key: &str) -> Self {
        let mut this = self.keeping_data_beside(&path);
        let projects = path.with_file_name("projects.json");
        let layouts = LayoutFile::new(path).for_window(key);
        this.recent = RecentProjects::load(projects, || layouts.projects());
        this.layouts = Some(layouts);
        this
    }

    /// The recent projects, side panel and browser data beside `path`,
    /// without keeping the chats.
    #[must_use]
    pub fn keeping_data_beside(mut self, path: &Path) -> Self {
        let side_panel = path.with_file_name("side-panel.json");
        self.side_panel = SidePanel::load(&side_panel);
        self.side_panel_file = Some(side_panel);
        self.data_dir = path.parent().map(Path::to_path_buf);
        self.agent_tools = path.parent().and_then(agent_tools::AgentTools::start);
        self.recent = RecentProjects::load(path.with_file_name("projects.json"), Vec::new);
        self
    }

    /// Shows `version`, the CLI of harness `agent`, in the status bar while
    /// the active chat runs on it. Its panel restarts that harness's chats
    /// left on an older one.
    #[must_use]
    pub fn showing_cli_version(
        mut self,
        agent: &'static str,
        version: Entity<CliVersion>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let workspace = cx.weak_entity();
        version.update(cx, |version, _| {
            version.count_chats_behind(move |installed, cx| {
                let workspace = workspace.upgrade();
                workspace.map_or(0, |it| it.read(cx).chats_behind(agent, installed, cx).len())
            });
        });
        let restart =
            cx.subscribe_in(
                &version,
                window,
                move |this, _, event, window, cx| match event {
                    CliVersionEvent::RestartChats => this.restart_chats_behind(agent, window, cx),
                    CliVersionEvent::Setup(setup) => {
                        this.cli_setup(agent, setup.clone(), window, cx);
                    }
                },
            );
        self.cli_versions.push(cli_update::ShownVersion {
            agent,
            view: version,
            _restart: restart,
        });
        self
    }

    /// The file shown in the active session's editor, if any.
    pub fn active_file(&self, cx: &gpui_kit::App) -> Option<PathBuf> {
        let editor = self.project(cx)?.read(cx).active_editor(cx);
        editor.read(cx).active_path(cx).map(Path::to_path_buf)
    }

    /// Follows the active session to its project.
    fn load_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.project(cx).map_or_else(
            || "Vortex".to_owned(),
            |project| format!("{} — Vortex", project.read(cx).name()),
        );
        window.set_window_title(&title);
        self.reload_config(window, cx);
        let watch = Self::watch_config(window, cx);
        let _previous = self.config_watch.replace(watch);
        if let Some(project) = self.project(cx).cloned() {
            // Also while the panel is closed: going to a file needs them.
            project.update(cx, |project, cx| project.scan_files(window, cx));
        }
        self.refresh_project(window, cx);
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = self.shown_root.clone().unwrap_or_default();
        let active_file = self.active_file(cx).map(|path| {
            let relative = path.strip_prefix(&root).unwrap_or(&path);
            vortex_sys::slashed(relative)
        });
        let project = self.project(cx);
        let name = project.map_or_else(|| "Vortex".to_owned(), |it| it.read(cx).name());
        let side_right = self.side_on_right(cx);
        v_flex()
            .id("workspace")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                closing::title_bar().child(
                    h_flex()
                        .w_full()
                        .pr_2()
                        .gap_2()
                        // Each button on the side of what it opens.
                        .when(!side_right, |bar| {
                            bar.children(self.render_panel_toggle(cx))
                        })
                        .children(self.render_aside_toggles(Slot::TitleLeft, cx))
                        .child(
                            // A row, so the menu's button keeps to the left.
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .justify_start()
                                .child(self.render_switcher(name, cx)),
                        )
                        .children(self.render_aside_toggles(Slot::TitleRight, cx))
                        .when(side_right, |bar| bar.children(self.render_panel_toggle(cx))),
                ),
            )
            .child(self.render_body(window, cx))
            .children(self.render_processes(window, cx))
            .when(
                config::window_settings(self.shown_root.as_deref(), cx)
                    .layout
                    .status_bar,
                |this| this.child(self.render_status_bar(&root, active_file, cx)),
            )
    }
}
