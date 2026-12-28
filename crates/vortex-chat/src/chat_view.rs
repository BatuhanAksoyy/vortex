//! The chat panel's state: one agent session, its transcript, the open
//! permission prompt and the composer. Layout lives in `layout`.

mod account_sign_in;
mod accounts;
mod accounts_panel;
pub(crate) mod accounts_state;
mod agent_switch;
mod agents_dialog;
mod agents_panel;
pub mod asking;
mod attachments;
mod cache_panel;
mod closed;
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
mod limit_notice;
mod limit_wait;
mod lookups;
mod mcp_panel;
mod mention_menu;
mod menu_keys;
mod mode;
mod model_panel;
mod native;
mod pages;
pub mod pasted;
mod picture_viewer;
mod pinned;
mod provider_sign_in;
pub(crate) use pinned::RowGeometry;
pub(crate) use trouble::Remedy;
mod idle_compact;
mod processes_page;
mod prompts;
mod recap;
pub mod remote;
pub mod remote_accounts;
pub mod remote_agents;
pub mod remote_ask;
mod remote_commands;
pub mod remote_controls;
pub mod remote_meters;
mod remote_pages;
pub mod remote_rows;
mod rows;
pub mod scroll;
mod session;
mod skills;
mod skills_panel;
mod slash_menu;
mod sleep;
mod start_over;
mod steps_strip;
mod tokens_panel;
mod trouble;
mod turn_keys;
mod unsaved;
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
    transcript::{Status, Transcript},
};
use accounts_state::AccountsPanel;
pub use fit::COMPACT_BELOW;
use history::Conversation;
pub use history::{ChatEvent, Stored};
pub use lookups::Reading;
use slash_menu::SlashMenu;

/// A running agent process. Dropping it stops the process.
struct LiveSession {
    /// How often its account had been signed in again as it started.
    renewals: u32,
    pid: Option<u32>,
    commands: async_channel::Sender<SessionCommand>,
    _driver: Task<()>,
    _events: Task<()>,
}

/// What the chat knows of a usage limit it met.
#[derive(Default)]
struct Limit {
    /// Lifts a usage limit when its reset time comes.
    timer: Option<Task<()>>,
    /// A usage limit cut the last turn off; another account carries it on.
    cut: bool,
    /// Where a message was told to wait for the limit, which sending it
    /// needs.
    window: Option<gpui_kit::AnyWindowHandle>,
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
    Mcp,
    Models,
    Look,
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
    choice: accounts_state::Choice,
    accounts_panel: AccountsPanel,
    cwd: PathBuf,
    transcript: Transcript,
    /// Entries the user toggled away from their default expansion.
    toggled: HashSet<u64>,
    reader: lookups::Reader,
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
    scroll: scroll::Scroll,
    /// Whether the chat is narrow; see `fit`.
    fit: fit::Fit,
    composer: Entity<TextareaState>,
    typing: composer_box::Typing,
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
    skills: skills::SkillsPanel,
    /// The MCP server being turned on or off, until the agent lists it again.
    mcp_changing: Option<String>,
    hooks: hooks::HooksPanel,
    /// A picture shown at full size over the chat.
    viewer: picture_viewer::PictureViewer,
    /// Pictures and files to send with the next message.
    attachments: Vec<crate::attachment::Attachment>,
    pasted: pasted::LongPastes,
    drafting: closed::Drafting,
    /// The subagents view, open over this chat only.
    agents: Option<Entity<agents_dialog::AgentsDialog>>,
    spinner: rows::Spinner,
    limit: Limit,
    /// What the agent warned of before anything was said here.
    held_warnings: Vec<String>,
    /// The site the agent's browser waits for the user's leave on, which the
    /// browser panel asks about; the phone is asked too.
    site_ask: Option<String>,
    /// Redraws the cache button when the prompt cache expires.
    cache_timer: Option<Task<()>>,
    usage_asks: usage_ask::UsageAsks,
    busy: while_running::Busy,
    steps_strip: steps_strip::StepsStrip,
    _subscriptions: Vec<Subscription>,
}

impl ChatView {
    /// Whether the chat is narrow, and its buttons show icons and values
    /// without the words that go with them.
    #[must_use]
    pub fn is_compact(&self) -> bool {
        self.fit.is_compact()
    }

    /// The chat's size as last drawn; none before.
    #[must_use]
    pub fn size(&self) -> gpui_kit::Size<Pixels> {
        self.fit.size()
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
            choice: accounts_state::Choice::default(),
            account: accounts::first_added(accounts.read(cx), backend.name()),
            agent: agent_switch::fresh_agent(backend.name(), cx),
            backends: None,
            handoff: None,
            accounts,
            accounts_panel: AccountsPanel::default(),
            cwd,
            transcript: Transcript::default(),
            toggled: HashSet::new(),
            reader: lookups::Reader::default(),
            session: None,
            process_meter,
            processes_page: None,
            conversation: None,
            history_load: None,
            scroller: cx.new(|cx| MessageScrollerState::new(1, cx)),
            transcript_width: Rc::default(),
            geometry: RowGeometry::default(),
            scroll: scroll::Scroll::default(),
            fit: fit::Fit::default(),
            composer,
            typing: composer_box::Typing::default(),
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
            skills: skills::SkillsPanel::new(window, cx),
            mcp_changing: None,
            hooks: hooks::HooksPanel::new(window, cx),
            agents: None,
            attachments: Vec::new(),
            pasted: pasted::LongPastes::default(),
            drafting: closed::Drafting::default(),
            viewer: picture_viewer::PictureViewer::new(cx),
            spinner: rows::Spinner::default(),
            limit: Limit::default(),
            held_warnings: Vec::new(),
            site_ask: None,
            cache_timer: None,
            usage_asks: usage_ask::UsageAsks::new(cx),
            busy: while_running::Busy::default(),
            steps_strip: steps_strip::StepsStrip::default(),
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
    ) -> Vec<Subscription> {
        let subscription = Self::follow_composer(composer, window, cx);
        let [accounts_changed, closed] = Self::follow_accounts(accounts, window, cx);
        let activation = cx.observe_window_activation(window, Self::watch_for_recap);
        let mut all = vec![subscription, accounts_changed, closed, activation];
        all.extend(Self::follow_closing(cx));
        all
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
            this.follow_renewal(window, cx);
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
}

impl Focusable for ChatView {
    fn focus_handle(&self, cx: &gpui_kit::App) -> FocusHandle {
        self.page_focus(cx).unwrap_or_else(|| match &self.prompt {
            Some(prompt) if !prompt.above_draft => prompt.focus.clone(),
            _ => self.composer.read(cx).focus_handle(cx),
        })
    }
}
