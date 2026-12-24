//! The chat panel's state: one agent session, its transcript, the open
//! permission prompt and the composer. Layout lives in `layout`.

mod accounts;
pub(crate) use accounts::first_added;
mod accounts_panel;
mod accounts_state;
mod agent_switch;
mod agents_dialog;
mod agents_panel;
pub mod asking;
pub(crate) mod attachments;
mod cache_panel;
mod composer;
mod composer_box;
mod context_panel;
mod effort_menu;
mod find;
mod fit;
mod handoff;
mod header;
mod history;
mod hook_form;
mod hooks;
mod hooks_panel;
mod install_card;
mod layout;
mod menu_keys;
mod mode;
mod model_panel;
mod native;
mod picture_viewer;
mod pinned;
mod provider_sign_in;
pub(crate) use pinned::RowGeometry;
mod idle_compact;
mod processes_page;
mod prompts;
mod recap;
pub mod remote;
pub mod remote_accounts;
mod remote_agents;
mod remote_commands;
pub mod remote_controls;
pub mod remote_meters;
mod remote_pages;
mod session;
mod skills;
mod skills_panel;
mod slash_menu;
mod sleep;
mod tokens_panel;
mod turn_keys;
mod usage_ask;
pub mod while_running;

use std::{cell::Cell, collections::HashSet, path::PathBuf, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyView, Context, Entity, FocusHandle, Focusable, Pixels, Subscription, Task, Window,
    component::{input::TextareaState, message_scroller::MessageScrollerState},
};
use vortex_accounts::Accounts;
use vortex_agent::{AgentBackend, SessionCommand};

use crate::{
    agent_state::AgentState,
    skill_menu::SkillMenu,
    spinner,
    transcript::{Change, Status, Transcript},
};
use accounts_state::AccountsPanel;
use history::Conversation;
pub use history::{ChatEvent, Stored};
use slash_menu::SlashMenu;

/// A running agent process. Dropping it stops the process.
struct LiveSession {
    pid: Option<u32>,
    commands: async_channel::Sender<SessionCommand>,
    _driver: Task<()>,
    _events: Task<()>,
}

/// The prompt shown in place of the composer while a request waits: a
/// permission question, or the agent's own questions.
struct ShownPrompt {
    request_id: String,
    view: AnyView,
    focus: FocusHandle,
    /// The composer holds a draft, from before this opened or typed at it
    /// since, so it stays below.
    above_draft: bool,
    _events: Subscription,
}

/// The panels the header and composer strip open; one is open at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StripPanel {
    Tokens,
    Usage,
    Context,
    Cache,
    Skills,
    Hooks,
    Models,
}

pub struct ChatView {
    backend: Rc<dyn AgentBackend>,
    /// The harnesses the chat may switch to while blank; `None` offers none.
    backends: Option<crate::Backends>,
    /// The conversation another harness held, for the first process of the
    /// one that took it over.
    handoff: Option<String>,
    /// Shared by every chat; added accounts show in all of them.
    accounts: Entity<Accounts>,
    /// The added account the chat runs with, by id; `None` is the user's
    /// usual sign-in.
    account: Option<String>,
    /// A deliberate choice of the usual sign-in survives account refreshes.
    prefer_usual: bool,
    accounts_panel: AccountsPanel,
    cwd: PathBuf,
    transcript: Transcript,
    /// Entries the user toggled away from their default expansion.
    toggled: HashSet<u64>,
    session: Option<LiveSession>,
    /// What the agent's processes use; `None` when the app reads none.
    process_meter: Option<Entity<crate::processes::ProcessMeter>>,
    processes_page: Option<(Entity<crate::processes::ProcessesDialog>, Subscription)>,
    /// The stored conversation shown; a process started after the last one
    /// ended resumes it.
    conversation: Option<Conversation>,
    /// Reads a reopened conversation's messages.
    history_load: Option<Task<()>>,
    agent: AgentState,
    /// Transcript rows plus one trailing row for the spinner.
    scroller: Entity<MessageScrollerState>,
    /// The transcript's width last frame, and how many times it changed.
    transcript_width: Rc<Cell<(Option<Pixels>, u32)>>,
    /// Where the transcript's rows last painted sat; see `pinned`.
    geometry: RowGeometry,
    /// Whether the chat is narrow; see `fit`.
    fit: fit::Fit,
    composer: Entity<TextareaState>,
    /// The message the agent predicts the user sends next, offered in the
    /// empty composer.
    suggestion: Option<String>,
    recap: recap::RecapWatch,
    idle_compact: idle_compact::IdleCompact,
    kept: crate::kept_notes::KeptNotes,
    cli: session::CliRun,
    sleep: sleep::Sleep,
    find: Option<find::Find>,
    /// The sent message Up last put in the box, by its place from the
    /// newest, while the box still holds it unchanged.
    recalled: Option<(usize, String)>,
    slash: SlashMenu,
    models: native::ModelChoice,
    open_panel: Option<StripPanel>,
    prompt: Option<ShownPrompt>,
    skill_menu: SkillMenu,
    /// Reads the skills again until a saved state shows up.
    skill_check: Option<Task<()>>,
    hooks: hooks::HooksPanel,
    /// A picture shown at full size over the chat.
    viewer: picture_viewer::PictureViewer,
    /// Pictures and files to send with the next message.
    attachments: Vec<attachments::Attachment>,
    /// The subagents view, open over this chat only.
    agents: Option<Entity<agents_dialog::AgentsDialog>>,
    spinner_frame: usize,
    spinner: Option<Task<()>>,
    /// Lifts a usage limit when its reset time comes.
    limit_timer: Option<Task<()>>,
    /// A usage limit cut the last turn off; another account carries it on.
    cut_by_limit: bool,
    /// The site the agent's browser waits for the user's leave on, which the
    /// browser panel asks about; the phone is asked too.
    site_ask: Option<String>,
    /// Redraws the cache button when the prompt cache expires.
    cache_timer: Option<Task<()>>,
    usage_asks: usage_ask::UsageAsks,
    busy: while_running::Busy,
    _subscriptions: Vec<Subscription>,
}

impl ChatView {
    /// Whether the chat is narrow, and its buttons show icons and values
    /// without the words that go with them.
    #[must_use]
    pub fn is_compact(&self) -> bool {
        self.fit.is_compact()
    }

    pub fn new(
        backend: Rc<dyn AgentBackend>,
        accounts: Entity<Accounts>,
        cwd: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let composer = composer_box::new_composer(backend.name(), window, cx);
        let subscriptions = Self::subscriptions(&composer, &accounts, window, cx);
        let (process_meter, meter_opened) = Self::new_meter(window, cx);
        let mut view = Self {
            prefer_usual: false,
            account: accounts::first_added(accounts.read(cx), backend.name()),
            agent: agent_switch::fresh_agent(backend.name(), cx),
            backends: None,
            handoff: None,
            accounts,
            accounts_panel: AccountsPanel::default(),
            cwd,
            transcript: Transcript::default(),
            toggled: HashSet::new(),
            session: None,
            process_meter,
            processes_page: None,
            conversation: None,
            history_load: None,
            scroller: cx.new(|cx| MessageScrollerState::new(1, cx)),
            transcript_width: Rc::default(),
            geometry: RowGeometry::default(),
            fit: fit::Fit::default(),
            composer,
            suggestion: None,
            recap: recap::RecapWatch::default(),
            idle_compact: idle_compact::IdleCompact::default(),
            kept: crate::kept_notes::KeptNotes::default(),
            cli: session::CliRun::default(),
            sleep: sleep::Sleep::default(),
            find: None,
            recalled: None,
            slash: SlashMenu::default(),
            models: native::ModelChoice::default(),
            open_panel: None,
            prompt: None,
            skill_menu: SkillMenu::default(),
            skill_check: None,
            hooks: hooks::HooksPanel::new(window, cx),
            agents: None,
            attachments: Vec::new(),
            viewer: picture_viewer::PictureViewer::new(cx),
            spinner_frame: 0,
            spinner: None,
            limit_timer: None,
            cut_by_limit: false,
            site_ask: None,
            cache_timer: None,
            usage_asks: usage_ask::UsageAsks::new(cx),
            busy: while_running::Busy::default(),
            backend,
            _subscriptions: subscriptions.into_iter().chain(meter_opened).collect(),
        };
        // Started now, not on the first message: the composer shows the
        // models, mode and context the agent reports when it starts.
        // Deferred, so a chat created to reopen a conversation starts only
        // the process that resumes it.
        cx.defer_in(window, Self::warm_session);
        view.recall_usage(cx);
        view
    }

    fn subscriptions(
        composer: &Entity<TextareaState>,
        accounts: &Entity<Accounts>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 4] {
        let subscription = Self::follow_composer(composer, window, cx);
        let [accounts_changed, closed] = Self::follow_accounts(accounts, window, cx);
        let activation = cx.observe_window_activation(window, Self::watch_for_recap);
        [subscription, accounts_changed, closed, activation]
    }

    fn warm_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.cli.deferred {
            self.ensure_session(window, cx);
        }
    }

    /// The chat's process meter, where the app reads processes, and the
    /// subscription that opens its page.
    fn new_meter(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (
        Option<Entity<crate::processes::ProcessMeter>>,
        Option<Subscription>,
    ) {
        let meter = crate::processes::ProcessMeter::for_chat(cx.entity().downgrade(), cx);
        let opened = meter
            .as_ref()
            .map(|meter| Self::follow_meter(meter, window, cx));
        (meter, opened)
    }

    /// Follows the accounts, and leaves their usage ledgers once closed.
    fn follow_accounts(
        accounts: &Entity<Accounts>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        let closed = Self::forget_share_when_closed(cx);
        let changed = cx.observe_in(accounts, window, |this, _, window, cx| {
            this.leave_removed_account(window, cx);
            this.adopt_added_account(window, cx);
            // Another chat with the same account may have learned newer
            // usage.
            this.recall_usage(cx);
            cx.notify();
        });
        [changed, closed]
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.transcript.status()
    }

    pub fn interrupt(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.send_command(SessionCommand::Interrupt);
        cx.notify();
    }

    /// Shows the pinned message in full, or in one line again.
    fn toggle_pinned_text(&mut self, id: u64, cx: &mut Context<Self>) {
        self.geometry.toggle_expanded(id);
        cx.notify();
    }

    pub fn toggle_expanded(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.toggled.remove(&id) {
            self.toggled.insert(id);
        }
        self.scroller.update(cx, MessageScrollerState::remeasure);
        self.refresh_find(false, cx);
    }

    fn apply_change(&mut self, change: Change, cx: &mut Context<Self>) {
        let len = self.transcript.len();
        self.scroller.update(cx, |scroller, cx| {
            if let Some(index) = change.updated {
                scroller.remeasure_items(index..index + 1, cx);
            }
            if change.appended > 0 {
                let tail = len - change.appended;
                scroller.splice(tail..tail, change.appended, cx);
            }
        });
        self.sync_spinner(cx);
        self.refresh_find(false, cx);
        cx.notify();
    }

    fn next_spinner_frame(&mut self, cx: &mut Context<Self>) {
        // Still while the agent only waits for an answer.
        if !self.remote_asking() {
            self.spinner_frame += 1;
            cx.notify();
        }
    }

    /// Runs the spinner's frame timer while a turn is in progress.
    fn sync_spinner(&mut self, cx: &mut Context<Self>) {
        let running = self.status() == Status::Running;
        if running == self.spinner.is_some() {
            return;
        }
        let tail = self.transcript.len();
        self.scroller.update(cx, |scroller, cx| {
            scroller.remeasure_items(tail..tail + 1, cx)
        });
        self.spinner = running.then(|| cx.spawn(Self::animate_spinner));
    }

    async fn animate_spinner(this: gpui_kit::WeakEntity<Self>, cx: &mut gpui_kit::AsyncApp) {
        let mut alive = true;
        while alive {
            cx.background_executor().timer(spinner::FRAME).await;
            alive = this.update(cx, Self::next_spinner_frame).is_ok();
        }
    }
}

impl Focusable for ChatView {
    fn focus_handle(&self, cx: &gpui_kit::App) -> FocusHandle {
        match &self.prompt {
            Some(prompt) if !prompt.above_draft => prompt.focus.clone(),
            _ => self.composer.read(cx).focus_handle(cx),
        }
    }
}
