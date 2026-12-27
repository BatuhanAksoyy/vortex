//! The `@` menu above the composer: the project's files and folders that
//! match the path being typed, driven from the keyboard like the `/` menu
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

/// What the menu lists and which row is chosen.
#[derive(Default)]
pub(super) struct MentionMenu {
    find: Option<FindFiles>,
    /// The word being typed, `None` where it is no mention.
    word: Option<Range<usize>>,
    typed: String,
    found: Vec<String>,
    selected: usize,
    /// Escape closes the menu until something else is typed.
    dismissed: bool,
    scroll: ScrollHandle,
}

impl MentionMenu {
    fn shown(&self) -> &[String] {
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
        self.typing.mentions.found = find.map_or_else(Vec::new, |find| find(typed, cx));
        typed.clone_into(&mut self.typing.mentions.typed);
        self.typing.mentions.selected = 0;
        self.typing.mentions.dismissed = false;
        self.typing.mentions.scroll.scroll_to_item(0);
        cx.notify();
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
        let Some(path) = chosen else {
            return false;
        };
        self.mention(&path, window, cx);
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
        let rows = found.iter().enumerate().map(|(index, path)| {
            Self::mention_row(path, index == self.typing.mentions.selected, cx)
        });
        Some(
            menu_surface("chat-mentions", &self.typing.mentions.scroll, cx)
                .children(rows)
                .into_any_element(),
        )
    }

    /// The name, then the folder it is in.
    fn mention_row(path: &str, selected: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let bare = path.trim_end_matches('/');
        let (folder, name) = bare.rsplit_once('/').unwrap_or(("", bare));
        let name = format!("{name}{}", &path[bare.len()..]);
        let id = SharedString::from(format!("chat-mention-{path}"));
        let picked = path.to_owned();
        menu_row(id, SharedString::from(path.to_owned()), selected, cx)
            .child(div().flex_none().child(name))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(folder.to_owned()),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.mention(&picked, window, cx);
            }))
    }
}
