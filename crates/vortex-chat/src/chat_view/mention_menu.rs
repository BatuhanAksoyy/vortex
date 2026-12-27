//! The `@` menu above the composer: the project's files and folders that
//! match the path being typed, and the kinds of subagents, driven from the keyboard like the `/` menu
//! (see `menu_keys`). A picked one is named in the message, which is how
//! the agents' own terminals take it.

use std::{ops::Range, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, ScrollHandle, SharedString, Window, component::ActiveTheme as _, div,
};

use super::{
    ChatView,
    slash_menu::{menu_row, menu_surface, wrap},
};
use crate::{mention, scale::ScaledText as _};

/// The files and folders of the project that match what is typed, best
/// first, each from the project's folder with `/` between names, and after
/// a folder's.
pub type FindFiles = Rc<dyn Fn(&str, &App) -> Vec<String>>;

/// What an `@` can name.
#[derive(Clone)]
enum Named {
    /// By its path.
    File(String),
    /// A kind of subagent, which the agent then starts for the message.
    Type { name: String, description: String },
}

impl Named {
    /// How a kind of subagent is told from a file.
    fn of_type(name: &str) -> String {
        format!("agent-{name}")
    }

    fn word(&self) -> String {
        match self {
            Self::File(path) => path.clone(),
            Self::Type { name, .. } => Self::of_type(name),
        }
    }
}

/// What the menu lists and which row is chosen.
#[derive(Default)]
pub(super) struct MentionMenu {
    find: Option<FindFiles>,
    /// The word being typed, `None` where it is no mention.
    word: Option<Range<usize>>,
    typed: String,
    found: Vec<Named>,
    selected: usize,
    /// Escape closes the menu until something else is typed.
    dismissed: bool,
    scroll: ScrollHandle,
}

impl MentionMenu {
    fn shown(&self) -> &[Named] {
        if self.dismissed || self.word.is_none() {
            &[]
        } else {
            &self.found
        }
    }
}

impl ChatView {
    /// Looks the files an `@` can name up with `find`.
    pub fn find_files_with(&mut self, find: FindFiles) {
        self.typing.mentions.find = Some(find);
    }

    /// Follows the composer: called whenever its text changes.
    pub(super) fn sync_mentions(&mut self, cx: &mut Context<Self>) {
        let composer = self.composer.read(cx);
        let text = composer.value();
        let Some((word, typed)) = mention::typed(&text, composer.cursor()) else {
            if self.typing.mentions.word.take().is_some() {
                cx.notify();
            }
            return;
        };
        let reopened = self.typing.mentions.word.replace(word).is_none();
        if !reopened && typed == self.typing.mentions.typed {
            return;
        }
        let find = self.typing.mentions.find.clone();
        let files = find.map_or_else(Vec::new, |find| find(typed, cx));
        let mut named = self.types_named(typed);
        named.extend(files.into_iter().map(Named::File));
        self.typing.mentions.found = named;
        typed.clone_into(&mut self.typing.mentions.typed);
        self.typing.mentions.selected = 0;
        self.typing.mentions.dismissed = false;
        self.typing.mentions.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// The kinds of subagents whose name starts as `typed`; all of them once
    /// it is `agent`, and none before anything is typed.
    fn types_named(&self, typed: &str) -> Vec<Named> {
        let typed = typed.to_lowercase();
        let starts = |name: &str| {
            let name = name.to_lowercase();
            name.starts_with(&typed) || Named::of_type(&name).starts_with(&typed)
        };
        let all = self.agent.agent_types().iter();
        all.filter(|kind| !typed.is_empty() && starts(&kind.name))
            .map(|kind| Named::Type {
                name: kind.name.clone(),
                description: kind.description.clone(),
            })
            .collect()
    }

    /// Writes the kind of subagent `name` in the message box, after what is
    /// in it.
    pub(super) fn name_agent_type(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composer.update(cx, |composer, cx| {
            let written = composer.value();
            let space = if written.is_empty() || written.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let text = format!("{written}{space}@{} ", Named::of_type(name));
            let end = text.len();
            composer.replace_all(text, window, cx);
            composer.set_selected_range(end..end, cx);
            composer.focus(window, cx);
        });
    }

    /// Moves the choice by `step` rows; `false` when the menu is closed.
    pub(super) fn move_mention_choice(&mut self, step: isize, cx: &mut Context<Self>) -> bool {
        let count = self.typing.mentions.shown().len();
        if count == 0 {
            return false;
        }
        self.typing.mentions.selected = wrap(self.typing.mentions.selected, step, count);
        self.typing
            .mentions
            .scroll
            .scroll_to_item(self.typing.mentions.selected);
        cx.notify();
        true
    }

    /// Names the chosen file in the message; `false` when the menu is
    /// closed.
    pub(super) fn pick_mention_choice(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let chosen = self
            .typing
            .mentions
            .shown()
            .get(self.typing.mentions.selected)
            .cloned();
        let Some(chosen) = chosen else {
            return false;
        };
        self.mention(&chosen.word(), window, cx);
        true
    }

    /// Closes the menu until something else is typed; `false` when it is
    /// already closed.
    pub(super) fn dismiss_mentions(&mut self, cx: &mut Context<Self>) -> bool {
        if self.typing.mentions.shown().is_empty() {
            return false;
        }
        self.typing.mentions.dismissed = true;
        cx.notify();
        true
    }

    fn mention(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(word) = self.typing.mentions.word.clone() else {
            return;
        };
        let text = self.composer.read(cx).value();
        let (text, cursor) = mention::complete(&text, &word, path);
        self.composer.update(cx, |composer, cx| {
            composer.replace_all(text, window, cx);
            composer.set_selected_range(cursor..cursor, cx);
            composer.focus(window, cx);
        });
        self.sync_mentions(cx);
    }

    pub(super) fn render_mentions(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let found = self.typing.mentions.shown();
        if found.is_empty() {
            return None;
        }
        let rows = found.iter().enumerate().map(|(index, named)| {
            Self::mention_row(named, index == self.typing.mentions.selected, cx)
        });
        Some(
            menu_surface("chat-mentions", &self.typing.mentions.scroll, cx)
                .children(rows)
                .into_any_element(),
        )
    }

    /// The name, then the folder a file is in or what a kind is for.
    fn mention_row(named: &Named, selected: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let picked = named.word();
        let (name, about) = match named {
            Named::File(path) => {
                let bare = path.trim_end_matches('/');
                let (folder, name) = bare.rsplit_once('/').unwrap_or(("", bare));
                (format!("{name}{}", &path[bare.len()..]), folder.to_owned())
            }
            Named::Type { name, description } => {
                (format!("{name} (subagent)"), first_line(description))
            }
        };
        let id = SharedString::from(format!("chat-mention-{picked}"));
        menu_row(id, SharedString::from(picked.clone()), selected, cx)
            .child(div().flex_none().child(name))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(about),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.mention(&picked, window, cx);
            }))
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_owned()
}
