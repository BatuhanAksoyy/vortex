//! The kinds of subagents the agent can start: the project's and the user's
//! own, whose model is picked here and written to their files, and the ones
//! that came with the agent.

mod row;

use std::path::PathBuf;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, SharedString, Subscription, Task, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
};
use vortex_agent::{AgentType, OwnTypes, TypeSource};

use super::{AgentsDialog, CORNER_ROOM, ChatView, Page};
use crate::{
    ChatEvent,
    scale::{ScaledButton as _, ScaledText as _},
};

#[derive(Default)]
pub(super) struct Types {
    own: OwnTypes,
    /// The name of a new one, while it is typed.
    naming: Option<(Entity<InputState>, Subscription)>,
    trouble: Option<String>,
    /// The reading or writing under way; a later one takes its place.
    work: Option<Task<()>>,
}

impl Types {
    fn about(&self) -> String {
        match &self.own.all_on {
            Some(model) => format!(
                "The setting “Claude Code subagent model” has every subagent run on {model}, \
                 whatever its type says."
            ),
            None => "A model picked here is written to the type's file. Sessions started from \
                     now on use it."
                .to_owned(),
        }
    }

    fn take(&mut self, own: anyhow::Result<OwnTypes>) {
        match own {
            Ok(own) => self.own = own,
            Err(error) => self.trouble = Some(format!("{error:#}")),
        }
    }
}

impl AgentsDialog {
    pub(super) fn show_types(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_types(cx);
        self.go(Page::Types, window, cx);
    }

    pub(in crate::chat_view) fn read_types(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.chat.upgrade() else {
            return;
        };
        let chat = chat.read(cx);
        let read = chat.backend.own_agent_types(&chat.cwd);
        let read = cx.background_spawn(read);
        self.types.work = Some(cx.spawn(async move |this, cx| {
            let own = read.await;
            let _ = this.update(cx, |this, cx| {
                this.types.take(own);
                cx.notify();
            });
        }));
    }

    /// Has the kind in `file` run on `model`, or with `None` on the chat's.
    fn run_type_on(&mut self, file: PathBuf, model: Option<String>, cx: &mut Context<Self>) {
        let Some(chat) = self.chat.upgrade() else {
            return;
        };
        let write = chat.read(cx).backend.set_type_model(file, model);
        let write = cx.background_spawn(write);
        self.types.work = Some(cx.spawn(async move |this, cx| {
            let written = write.await;
            let _ = this.update(cx, |this, cx| {
                this.types.trouble = written.err().map(|error| format!("Not changed: {error:#}"));
                this.read_types(cx);
            });
        }));
    }

    fn name_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Name, such as code-reviewer"));
        input.update(cx, |input, cx| input.focus(window, cx));
        let entered = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.make_type(window, cx),
            InputEvent::Change => {
                this.types.trouble = None;
                cx.notify();
            }
            _ => {}
        });
        self.types.naming = Some((input, entered));
        cx.notify();
    }

    fn make_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(chat), Some((input, _))) = (self.chat.upgrade(), &self.types.naming) else {
            return;
        };
        let name = input.read(cx).value().trim().to_owned();
        let chat = chat.read(cx);
        match chat.backend.new_agent_type(&chat.cwd, &name) {
            Ok(file) => {
                self.types.naming = None;
                self.read_types(cx);
                self.open_type(file, window, cx);
            }
            Err(error) => {
                self.types.trouble = Some(format!("{error:#}"));
                cx.notify();
            }
        }
    }

    fn open_type(&self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.chat.update(cx, |chat, cx| {
            if !chat.agents_beside(cx) {
                chat.close_agents(window, cx);
            }
            cx.emit(ChatEvent::OpenFile { path, line: None });
        });
    }

    /// Names the kind in the message being written.
    fn use_type(&self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.chat.update(cx, |chat, cx| {
            if !chat.agents_beside(cx) {
                chat.close_agents(window, cx);
            }
            chat.name_agent_type(name, window, cx);
        });
    }

    pub(super) fn types_page(&self, chat: &ChatView, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let naming = self
            .types
            .naming
            .as_ref()
            .map(|(input, _)| Input::new(input).small().aria_label("Name of the new type"));
        let trouble = self.types.trouble.clone().map(|trouble| {
            div()
                .id("chat-agent-types-trouble")
                .test_support()
                .aria_label(SharedString::from(trouble.clone()))
                .text_caption()
                .text_color(theme.danger)
                .child(trouble)
        });
        v_flex()
            .size_full()
            .child(header(cx))
            .child(
                v_flex()
                    .id("chat-agent-types")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .gap_3()
                    .child(caption(&self.types.about(), cx))
                    .children(naming)
                    .children(trouble)
                    .children(self.groups(chat, cx)),
            )
            .into_any_element()
    }

    fn groups(&self, chat: &ChatView, cx: &Context<Self>) -> Vec<AnyElement> {
        let listed = listed(&self.types.own.types, chat.agent.agent_types());
        let groups = [
            (TypeSource::Project, "This project"),
            (TypeSource::User, "Yours, in every project"),
            (TypeSource::Included, "Included"),
        ];
        let groups = groups.into_iter().map(|(source, title)| {
            let kinds = listed.iter().filter(|kind| kind.source == source);
            let models = chat.agent.models();
            let rows: Vec<_> = kinds.map(|kind| row::row(kind, models, cx)).collect();
            (title, rows)
        });
        groups
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(title, rows)| {
                let group = v_flex().gap_1().child(caption(title, cx));
                group.children(rows).into_any_element()
            })
            .collect()
    }
}

fn caption(text: &str, cx: &App) -> impl IntoElement + use<> {
    div()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .child(text.to_owned())
}

/// The kinds with files, then the others the agent says it has.
fn listed(own: &[AgentType], told: &[AgentType]) -> Vec<AgentType> {
    let known = |name: &str| own.iter().any(|kind| kind.name == name);
    let included = told.iter().filter(|kind| !known(&kind.name));
    own.iter().chain(included).cloned().collect()
}

fn header(cx: &Context<AgentsDialog>) -> impl IntoElement + use<> {
    h_flex()
        .flex_none()
        .gap_2()
        .p_2()
        .pr(CORNER_ROOM)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            Button::new("chat-agent-types-back")
                .ghost()
                .row_icon(Lucide::ArrowLeft)
                .tooltip("Back")
                .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
        )
        .child(div().flex_1().min_w_0().truncate().child("Subagent types"))
        .child(
            Button::new("chat-agent-type-new")
                .ghost()
                .small()
                .label("New type…")
                .on_click(cx.listener(|this, _, window, cx| this.name_type(window, cx))),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str, source: TypeSource) -> AgentType {
        AgentType {
            name: name.into(),
            source,
            ..AgentType::default()
        }
    }

    #[test]
    fn one_with_a_file_is_listed_once() {
        let own = [kind("reviewer", TypeSource::Project)];
        let told = [
            kind("Plan", TypeSource::Included),
            kind("reviewer", TypeSource::Included),
        ];
        let listed = listed(&own, &told);
        let names: Vec<_> = listed
            .iter()
            .map(|kind| (&*kind.name, kind.source))
            .collect();
        assert_eq!(
            names,
            [
                ("reviewer", TypeSource::Project),
                ("Plan", TypeSource::Included)
            ]
        );
    }
}
