//! Switching a chat to another harness while it holds no conversation yet.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Window,
    component::{
        Selectable as _,
        button::{Button, ButtonGroup},
        h_flex,
    },
};

use super::{ChatEvent, ChatView};
use crate::{
    agent_setup::AgentSetup,
    agent_state::AgentState,
    backends::{Backends, title},
};

impl ChatView {
    /// A tab opened beside another may be used to resume history. Reuse
    /// the available choices until an action needs a process of its own.
    pub fn defer_session(&mut self, previous: &Self) {
        self.cli.deferred = true;
        if self.backend.name() == previous.backend.name() && self.account == previous.account {
            self.agent.apply(&vortex_agent::AgentEvent::ModelsChanged(
                previous.models().to_vec(),
            ));
            self.agent.apply(&vortex_agent::AgentEvent::CommandsChanged(
                previous.agent.commands().to_vec(),
            ));
        }
    }

    /// Has the chat's process wait until [`Self::shown`], as many reopened
    /// at once would each take their memory and start their servers.
    pub fn start_when_shown(&mut self) {
        self.cli.deferred = true;
        self.cli.unshown = true;
    }

    /// The chat's tab came to the front.
    pub fn shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cli.unshown {
            self.ensure_session(window, cx);
            cx.notify();
        }
    }

    /// Offers `backends` to pick from while the chat is blank.
    #[must_use]
    pub fn offering(mut self, backends: Backends) -> Self {
        self.offer(backends);
        self
    }

    /// The harnesses offered.
    #[must_use]
    pub fn backends(&self) -> Option<&Backends> {
        self.backends.as_ref()
    }

    pub fn offer(&mut self, backends: Backends) {
        self.backends = Some(backends);
    }

    /// Runs the chat on harness `name` from here on: its process restarts
    /// with that harness, on the account last used in the project, else its
    /// first added one. Only while the chat
    /// shows no conversation, which the other harness could not continue.
    pub fn use_agent(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_blank() {
            return;
        }
        if self.switch_backend(name, window, cx) {
            // The empty conversation the other harness started stays its own.
            self.conversation = None;
            self.warm_session(window, cx);
            cx.emit(ChatEvent::AccountChanged);
            cx.notify();
        }
    }

    /// Swaps in harness `name` and the account it starts on, with the
    /// process stopped; whether it was another harness.
    pub(super) fn switch_backend(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let account = self.first_sign_in(name, cx);
        self.switch_to_account(name, account, window, cx)
    }

    pub(super) fn switch_to_account(
        &mut self,
        name: &str,
        account: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(backend) = self.backends.as_ref().map(|backends| backends.get(name)) else {
            return false;
        };
        if backend.name() == self.backend.name() {
            return false;
        }
        self.backend = backend;
        self.session = None;
        // Vortex's tools are the chat's, whichever harness runs it.
        let tools = self.agent.tools.take();
        let modes = [self.mode_after_plan(), self.known_mode()];
        self.agent = fresh_agent(self.backend.name(), cx);
        self.agent.tools = tools;
        for mode in modes.into_iter().flatten() {
            self.start_in_mode(mode, cx);
        }
        self.choice.usual = account.is_none() && self.has_added_accounts(cx);
        self.account = account;
        self.recall_usage(cx);
        self.name_agent_in_composer(window, cx);
        true
    }

    /// The chat's harness and then the others it may hand over to.
    pub(super) fn offered_agents(&self, cx: &gpui_kit::App) -> Vec<&'static str> {
        let own = self.backend.name();
        let others = self.backends.iter().flat_map(Backends::iter);
        let others = others
            .map(|backend| backend.name())
            .filter(|name| *name != own && !AgentSetup::is_missing(name, cx));
        std::iter::once(own).chain(others).collect()
    }

    /// The other harnesses whose CLI is missing, which are not offered.
    pub(super) fn missing_agents(&self, cx: &gpui_kit::App) -> Vec<&'static str> {
        let own = self.backend.name();
        let others = self.backends.iter().flat_map(Backends::iter);
        others
            .map(|backend| backend.name())
            .filter(|name| *name != own && AgentSetup::is_missing(name, cx))
            .collect()
    }

    /// What the empty chat calls the agent: Claude, not Claude Code.
    pub(crate) fn agent_short_name(&self) -> &'static str {
        short_name(self.backend.name())
    }

    /// The harness picker a blank chat shows; `None` with a single harness.
    pub(crate) fn render_agent_picker(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let backends = self
            .backends
            .as_ref()
            .filter(|backends| backends.several())?;
        let current = self.backend.name();
        let names: Vec<&'static str> = (backends.iter())
            .map(|backend| backend.name())
            .filter(|name| *name == current || !AgentSetup::is_missing(name, cx))
            .collect();
        if names.len() < 2 {
            return None;
        }
        if self.fit.is_compact() && names.len() > 2 {
            return Some(self.wrapping_agent_picker(&names, cx));
        }
        let buttons = names.iter().map(|name| {
            Button::new(gpui_kit::SharedString::from(format!("chat-agent-{name}")))
                .label(title(name).to_owned())
                .selected(*name == current)
        });
        let picker = ButtonGroup::new("chat-agent-picker")
            .outline()
            .children(buttons)
            .on_click(cx.listener(move |this, clicked: &Vec<usize>, window, cx| {
                if let Some(name) = clicked.first().and_then(|ix| names.get(*ix)) {
                    this.use_agent(name, window, cx);
                }
            }));
        Some(picker.into_any_element())
    }

    /// Buttons of their own, which go on to a second line where a joined
    /// row of them would run out of the chat.
    fn wrapping_agent_picker(&self, names: &[&'static str], cx: &Context<Self>) -> AnyElement {
        let current = self.backend.name();
        let buttons = names.iter().map(|name| {
            let name = *name;
            Button::new(gpui_kit::SharedString::from(format!("chat-agent-{name}")))
                .outline()
                .label(title(name).to_owned())
                .selected(name == current)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.use_agent(name, window, cx);
                }))
        });
        h_flex()
            .max_w_full()
            .flex_wrap()
            .justify_center()
            .gap_1()
            .children(buttons)
            .into_any_element()
    }
}

/// A new process's state on harness `agent`, with the model last picked
/// there.
/// How the chat calls harness `name`'s agent in its sentences.
pub(super) fn short_name(name: &str) -> &'static str {
    match name {
        "codex" => "Codex",
        "opencode" => "OpenCode",
        "antigravity" => "Antigravity",
        _ => "Claude",
    }
}

pub(super) fn fresh_agent(agent: &str, cx: &gpui_kit::App) -> AgentState {
    let mut state = AgentState::default();
    if let Some(model) = crate::LastModels::of(agent, cx) {
        state.choose_model(&model);
    }
    state
}
