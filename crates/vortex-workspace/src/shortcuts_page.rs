//! The keyboard shortcuts page, beside the work like the settings page:
//! every command and what the text boxes do by themselves, with their keys,
//! searched by name, id or key. Keys are recorded by pressing them and
//! written to the user's `keybindings.json`, keeping its comments.

mod recording;
mod rows;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    SharedString, Subscription, TestSupportExt, Window,
    component::{
        ActiveTheme, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
};
use vortex_chat::scale::{BAR_HEIGHT, ScaledButton as _};
use vortex_keymap::{Keymap, Platform};

use crate::{
    commands::{COMMANDS, TEXT_COMMANDS},
    keys,
};
pub(crate) use recording::alone;
use recording::{Asked, Recording};

pub enum ShortcutsPageEvent {
    /// The file was written; the window binds the keys again.
    Changed,
    Close,
    OpenFile,
}

pub struct ShortcutsPage {
    /// The user's `keybindings.json`.
    file: PathBuf,
    /// What the file holds, empty while there is none.
    user: String,
    keymap: Keymap,
    search: Entity<InputState>,
    recording: Option<Recording>,
    asked: Option<Asked>,
    error: Option<SharedString>,
    focus: FocusHandle,
    _search: Subscription,
}

impl EventEmitter<ShortcutsPageEvent> for ShortcutsPage {}

/// A command of the list.
#[derive(Clone, Copy)]
struct Listed {
    id: &'static str,
    label: &'static str,
}

impl Listed {
    fn new(id: &'static str, label: &'static str) -> Self {
        Self { id, label }
    }

    /// Whether `query`, in lower case, is about it or its `keys`.
    fn matches(&self, query: &str, keys: &[String]) -> bool {
        let found = |text: &str| text.to_lowercase().contains(query);
        found(self.label) || found(self.id) || keys.iter().any(|keys| found(&keys::worded(keys)))
    }
}

impl ShortcutsPage {
    pub fn new(file: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search shortcuts"));
        let subscription = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let mut page = Self {
            file,
            user: String::new(),
            keymap: Keymap::default(),
            search,
            recording: None,
            asked: None,
            error: None,
            focus: cx.focus_handle(),
            _search: subscription,
        };
        page.reread(cx);
        page
    }

    /// Reads the file again, after it changed here or elsewhere.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.user = std::fs::read_to_string(&self.file).unwrap_or_default();
        match vortex_keymap::resolve(Some(&self.user), Platform::current()) {
            Ok(keymap) => self.keymap = keymap,
            Err(error) => self.error = Some(format!("{error:#}").into()),
        }
        cx.notify();
    }

    /// The keys of `command`, as the keymap writes them.
    fn keys(&self, command: &str, cx: &App) -> Vec<String> {
        keys::keys_of(command, &self.keymap, cx)
    }

    fn write(
        &mut self,
        change: impl FnOnce(&str) -> anyhow::Result<String>,
        cx: &mut Context<Self>,
    ) {
        let written = change(&self.user).and_then(|text| {
            if let Some(folder) = self.file.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&self.file, text)?;
            Ok(())
        });
        match written {
            Ok(()) => {
                self.reread(cx);
                cx.emit(ShortcutsPageEvent::Changed);
            }
            Err(error) => self.error = Some(format!("Not saved: {error:#}").into()),
        }
        cx.notify();
    }

    /// The commands the search finds, under the heads they are listed by.
    fn shown(&self, cx: &App) -> Vec<(&'static str, Vec<Listed>)> {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let commands = COMMANDS.iter().map(|it| Listed::new(it.id, it.label));
        let texts = TEXT_COMMANDS.iter().map(|it| Listed::new(it.id, it.label));
        let finds = |listed: &Listed| listed.matches(&query, &self.keys(listed.id, cx));
        [
            ("Commands", commands.filter(finds).collect::<Vec<_>>()),
            ("Editor and Text Boxes", texts.filter(finds).collect()),
        ]
        .into_iter()
        .filter(|(_, listed)| !listed.is_empty())
        .collect()
    }

    fn render_list(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let head = |text: SharedString| {
            div()
                .id(text.clone())
                .test_support()
                .px_3()
                .pt_3()
                .pb_1()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(text)
                .into_any_element()
        };
        let mut list = Vec::new();
        for (title, commands) in self.shown(cx) {
            list.push(head(title.into()));
            list.extend(commands.into_iter().map(|it| self.render_row(it, cx)));
        }
        if list.is_empty() {
            let query = self.search.read(cx).value();
            list.push(head(
                format!("No shortcuts match “{}”.", query.trim()).into(),
            ));
        }
        list
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .flex_none()
            .h(BAR_HEIGHT)
            .px_2()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().text_sm().child("Keyboard Shortcuts"))
            .child(
                div()
                    .flex_1()
                    .child(Input::new(&self.search).small().cleanable(true)),
            )
            .child(
                Button::new("shortcuts-open-file")
                    .ghost()
                    .control()
                    .label("Edit in keybindings.json")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ShortcutsPageEvent::OpenFile))),
            )
            .child(
                Button::new("shortcuts-close")
                    .ghost()
                    .control_icon(IconName::Close)
                    .tooltip("Close Keyboard Shortcuts")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ShortcutsPageEvent::Close))),
            )
    }
}

impl Focusable for ShortcutsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ShortcutsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let rows = self.render_list(cx);
        v_flex()
            .id("shortcuts-page")
            .test_support()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && this.recording.is_none() {
                    cx.stop_propagation();
                    cx.emit(ShortcutsPageEvent::Close);
                }
            }))
            .size_full()
            .rounded(theme.radius_lg)
            .bg(theme.background)
            .child(self.render_header(cx))
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .id("shortcuts-error")
                        .test_support()
                        .aria_label(error.clone())
                        .px_3()
                        .py_1()
                        .text_sm()
                        .text_color(theme.danger)
                        .child(error),
                )
            })
            .child(
                div()
                    .id("shortcuts-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
    }
}
