//! The skills panel the composer strip opens: what it asks the agent for,
//! and how a state chosen in it is saved and confirmed.

use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, Subscription, Task, Window,
    component::input::{InputEvent, InputState},
};
use vortex_agent::{AgentEvent, SessionCommand, SkillState};

use super::{ChatEvent, ChatView, StripPanel};
use crate::skill_menu::SkillMenu;

/// How long the CLI may take to pick up a saved setting before it is read
/// again.
const CHECK_DELAY: Duration = Duration::from_millis(300);

pub(super) struct SkillsPanel {
    pub(super) menu: SkillMenu,
    pub(super) search: Entity<InputState>,
    /// The skill shown in full, by name.
    pub(super) opened: Option<String>,
    /// Reads the skills again until a saved state shows up.
    check: Option<Task<()>>,
    _search: Subscription,
}

impl SkillsPanel {
    pub(super) fn new(window: &mut Window, cx: &mut Context<ChatView>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search skills"));
        let changes = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            menu: SkillMenu::default(),
            search,
            opened: None,
            check: None,
            _search: changes,
        }
    }
}

impl ChatView {
    /// Opens or closes the skills panel; opening asks for a fresh listing.
    /// The skills come from the agent, so a chat whose process ended starts
    /// one, as a message would.
    pub(super) fn set_skills_open(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.show_panel(StripPanel::Skills, open) {
            self.skills.menu.clear_messages();
            self.skills.opened = None;
            let search = self.skills.search.clone();
            search.update(cx, |search, cx| search.set_value("", window, cx));
            let focus = search.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
            if let Some(commands) = self.ensure_session(window, cx) {
                let _ = commands.try_send(SessionCommand::RefreshSkills);
            }
        }
        cx.notify();
    }

    /// Shows the skill `name` in full, or in one line again.
    pub(super) fn toggle_skill(&mut self, name: &str, cx: &mut Context<Self>) {
        let opened = self.skills.opened.as_deref() == Some(name);
        self.skills.opened = (!opened).then(|| name.to_owned());
        cx.notify();
    }

    /// Writes the skill's command in the message box, before what is in it.
    pub(super) fn use_skill(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set_skills_open(false, window, cx);
        self.composer.update(cx, |composer, cx| {
            let text = format!("/{command} {}", composer.value());
            let end = text.len();
            composer.replace_all(text, window, cx);
            composer.set_selected_range(end..end, cx);
            composer.focus(window, cx);
        });
    }

    pub(super) fn open_skill_file(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_skills_open(false, window, cx);
        cx.emit(ChatEvent::OpenFile { path, line: None });
    }

    pub(super) fn set_skill_state(
        &mut self,
        name: &str,
        state: SkillState,
        cx: &mut Context<Self>,
    ) {
        if !self.skills.menu.begin_save(name, state) {
            return;
        }
        let change = SessionCommand::SetSkillState {
            name: name.to_owned(),
            state,
        };
        if !self.send_command(change) {
            let error = format!("{} is not running.", self.agent_short_name());
            self.skills.menu.fail(name, &error);
        }
        cx.notify();
    }

    /// Folds the agent's skill news into the panel.
    pub(super) fn update_skills(&mut self, event: &AgentEvent, cx: &mut Context<Self>) {
        match event {
            AgentEvent::Skills(skills) => {
                if self.skills.menu.apply(skills.clone()) {
                    self.check_skills_later(cx);
                }
            }
            AgentEvent::SkillStateFailed { name, error } => self.skills.menu.fail(name, error),
            // A skill turned on or off adds or drops its command; the
            // listing may have changed with it.
            AgentEvent::CommandsChanged(_) if self.is_open(StripPanel::Skills) => {
                self.send_command(SessionCommand::RefreshSkills);
                return;
            }
            _ => return,
        }
        cx.notify();
    }

    fn check_skills_later(&mut self, cx: &mut Context<Self>) {
        self.skills.check = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CHECK_DELAY).await;
            let _ = this.update(cx, |this, _| {
                this.send_command(SessionCommand::RefreshSkills)
            });
        }));
    }
}
