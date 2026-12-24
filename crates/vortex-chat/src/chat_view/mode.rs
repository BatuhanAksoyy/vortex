//! Permission mode selection, confirmation and process defaults.

use gpui_kit::{
    Context, Window,
    component::{WindowExt as _, button::ButtonVariant, notification::Notification},
};
use vortex_agent::{AgentEvent, PermissionMode, SessionCommand};

use crate::agent_state::{mode_words, next_mode};

use super::ChatView;

const WARNING: &str = "The agent will run commands, change and delete files, and use the network \
                       without asking. Use it only in a sandbox or where you can lose the data.";

/// `OpenCode` asks little even in its plain mode and has no sandbox, so the
/// confirmation says what Bypass adds to a risk that is there already.
const OPENCODE_RISK: &str = " OpenCode has no sandbox and asks for almost nothing in any mode, so it \
                             can also delete files outside this project.";

impl ChatView {
    pub(super) fn choose_mode(
        &mut self,
        mode: PermissionMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if mode != PermissionMode::BypassPermissions {
            self.set_mode(mode, cx);
            return;
        }
        if self.mode() == mode {
            return;
        }
        let view = cx.entity().downgrade();
        let warning = if self.backend.name() == "opencode" {
            format!("{WARNING}{OPENCODE_RISK}")
        } else {
            WARNING.to_owned()
        };
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            alert
                .title("Bypass permissions in this chat?")
                .description(warning.clone())
                .confirm()
                .ok_text("Bypass Permissions")
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, _, cx| {
                    let _ = view.update(cx, |view, cx| view.set_mode(mode, cx));
                    true
                })
        });
    }

    /// Asks the agent to switch modes. The composer follows when the agent
    /// confirms; without a process the choice is kept for the next one.
    pub fn set_mode(&mut self, mode: PermissionMode, cx: &mut Context<Self>) {
        if !self.backend.supports_mode(mode) {
            return;
        }
        let before = self.agent.start_mode();
        self.agent.choose_mode(mode);
        if !self.send_command(SessionCommand::SetMode(mode)) {
            self.agent.apply(&AgentEvent::ModeChanged(mode));
        }
        if self.agent.start_mode() != before {
            cx.emit(super::ChatEvent::ChoicesChanged);
        }
        cx.notify();
    }

    /// Keep the draft while the agent asks before edits instead of working
    /// in the mode the user chose, and ask for that mode again: the agent may
    /// have refused it before.
    pub(super) fn can_send_in_mode(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mode) = self.agent.lost_mode() else {
            return true;
        };
        self.send_command(SessionCommand::SetMode(mode));
        let (label, _) = mode_words(self.backend.as_ref(), mode);
        let text = format!("{label} is not on yet. Send again once it is, or choose a mode.");
        window.push_notification(Notification::info(text), cx);
        false
    }

    pub fn cycle_mode(&mut self, cx: &mut Context<Self>) {
        let current = self.agent.mode();
        let mut mode = next_mode(current);
        while mode != current && !self.backend.supports_mode(mode) {
            mode = next_mode(mode);
        }
        self.set_mode(mode, cx);
    }

    #[must_use]
    pub fn mode(&self) -> PermissionMode {
        self.agent.mode()
    }

    /// The mode the agent reported or the user chose; `None` until then,
    /// while the user's own settings decide it. Never bypassing permissions:
    /// this is kept for the chat to reopen in, and that one is confirmed
    /// anew.
    #[must_use]
    pub fn known_mode(&self) -> Option<PermissionMode> {
        self.agent
            .start_mode()
            .filter(|mode| *mode != PermissionMode::BypassPermissions)
    }

    /// The mode a plan the user asked for goes on in once approved. Reopen
    /// the chat in it before [`Self::known_mode`] to keep it.
    #[must_use]
    pub fn mode_after_plan(&self) -> Option<PermissionMode> {
        self.agent.mode_after_plan()
    }

    /// Runs the chat in `mode` from its first process, as when a kept
    /// layout reopens it. Ignored once a process has started.
    pub fn start_in_mode(&mut self, mode: PermissionMode, cx: &mut Context<Self>) {
        if self.session.is_none() && self.backend.supports_mode(mode) {
            self.agent.choose_mode(mode);
            self.agent.apply(&AgentEvent::ModeChanged(mode));
            cx.notify();
        }
    }
}
