//! What a chat shows in place of its transcript while its harness's CLI is
//! missing: which one, and buttons that install it or say where it is. The
//! accounts panel offers the same for another harness's missing CLI.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, TestSupportExt as _, WeakEntity, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        spinner::Spinner,
        v_flex,
    },
    div,
};

use vortex_agent::AgentEvent;

use super::{ChatEvent, ChatView};
use crate::{
    agent_setup::{AgentSetup, Setup, is_not_found},
    backends::title,
};

impl ChatView {
    /// Says why the agent's process did not start.
    pub(super) fn not_started(&mut self, error: &anyhow::Error, cx: &mut Context<Self>) {
        // The system says the same of a folder that is not there as of a
        // program.
        let error = if !self.cwd.is_dir() {
            let folder = self.cwd.display();
            format!("the folder {folder} is not there. It was moved, renamed or deleted")
        } else if is_not_found(error) {
            return self.cli_missing(cx);
        } else {
            format!("{error:#}")
        };
        let ended = AgentEvent::Exited { error: Some(error) };
        let change = self.transcript.apply(ended);
        self.apply_change(change, cx);
    }

    /// Marks the chat's CLI missing, as starting it found.
    fn cli_missing(&mut self, cx: &mut Context<Self>) {
        let agent = self.backend.name();
        // A running installation, or why the last one failed, stays shown.
        if !AgentSetup::is_missing(agent, cx) {
            AgentSetup::set(agent, Some(Setup::Missing), cx);
        }
        cx.notify();
    }

    /// The CLI of harness `agent` was installed or found missing: the chat
    /// redraws, as its picker offers only installed harnesses, and a chat on
    /// it starts its process once it is there.
    pub fn cli_checked(&mut self, agent: &str, window: &mut Window, cx: &mut Context<Self>) {
        let own = agent == self.backend.name();
        if own && !AgentSetup::is_missing(agent, cx) && self.session.is_none() {
            self.warm_session(window, cx);
            self.read_unread(window, cx);
        }
        cx.notify();
    }

    pub(super) fn render_install_card(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let agent = self.backend.name();
        let setup = AgentSetup::of(agent, cx)?;
        let name = title(agent);
        let installing = setup == Setup::Installing;
        let button = Button::new("chat-install-agent")
            .primary()
            .small()
            .label(if installing {
                format!("Installing {name}…")
            } else {
                format!("Install {name}")
            })
            .disabled(installing)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ChatEvent::InstallAgent(agent))));
        let choose = Button::new("chat-choose-agent-path")
            .ghost()
            .small()
            .label("Choose path…")
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(ChatEvent::ChooseAgentPath(agent));
            }));
        let card = v_flex()
            .id("chat-install")
            .test_support()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_3()
            .px_6()
            .child(
                div()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(format!("{name} is not installed")),
            )
            .child(note(
                format!(
                    "Vortex runs {name} for this session. Install it, or choose where it is if it \
                     is installed somewhere Vortex does not look."
                ),
                cx,
            ))
            .child(h_flex().gap_2().child(button).child(choose))
            .when(installing, |card| card.child(Spinner::new().small()))
            .children(match setup {
                Setup::Failed(why) => Some(note(why, cx)),
                _ => None,
            })
            .children(self.render_agent_picker(cx))
            .into_any_element();
        Some(card)
    }
}

/// In the accounts panel, another harness whose CLI is missing, with the
/// same two ways out as the install card, as it cannot sign in without it.
pub(super) fn missing_row(
    agent: &'static str,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let installing = AgentSetup::of(agent, cx) == Some(Setup::Installing);
    let emit = |event: ChatEvent| {
        let view = view.clone();
        move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |_, cx| cx.emit(event.clone()));
        }
    };
    v_flex()
        .id(format!("chat-account-missing-{agent}"))
        .test_support()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!("{} is not installed.", title(agent))),
        )
        .child(
            h_flex()
                .gap_1()
                .child(
                    Button::new(format!("chat-account-install-{agent}"))
                        .ghost()
                        .xsmall()
                        .label(if installing {
                            "Installing…"
                        } else {
                            "Install"
                        })
                        .disabled(installing)
                        .on_click(emit(ChatEvent::InstallAgent(agent))),
                )
                .child(
                    Button::new(format!("chat-account-choose-{agent}"))
                        .ghost()
                        .xsmall()
                        .label("Choose path…")
                        .on_click(emit(ChatEvent::ChooseAgentPath(agent))),
                ),
        )
}

fn note(text: String, cx: &App) -> impl IntoElement {
    div()
        .max_w_96()
        .text_center()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}
