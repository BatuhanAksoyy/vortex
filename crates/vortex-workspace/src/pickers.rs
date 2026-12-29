//! Quick open (fuzzy file search) and the command palette, both shown in a
//! dialog built on gpui-kit's `Command`.

use std::{path::PathBuf, sync::Arc};

use gpui_kit::{
    Action, App, Context, Entity, EventEmitter, SharedString, Subscription, TestSupportExt, Window,
    component::{
        ActiveTheme as _, WindowExt,
        command::{Command, CommandItem, CommandState},
        h_flex,
    },
    div,
    prelude::*,
    rems,
};

use crate::{
    commands::{COMMANDS, CommandSpec},
    file_icon, keys,
    project::Project,
};

const MAX_RESULTS: usize = 200;
const DIALOG_WIDTH_REMS: f32 = 40.0;

/// What was picked.
pub struct Picked {
    /// `None` is the file the editor shows.
    pub file: Option<PathBuf>,
    /// From 0.
    pub line: Option<u32>,
}

/// `name:13` as the file wanted and the line in it, from 0. A colon with no
/// number after it belongs to a line still being typed.
fn wanted(query: &str) -> (&str, Option<u32>) {
    let Some((name, line)) = query.rsplit_once(':') else {
        return (query, None);
    };
    if line.is_empty() {
        return (name, None);
    }
    match line.trim().parse::<u32>() {
        Ok(line) => (name, Some(line.saturating_sub(1))),
        Err(_) => (query, None),
    }
}

pub struct QuickOpen {
    state: Entity<CommandState>,
    files: Arc<[PathBuf]>,
    matches: Vec<usize>,
    query: String,
    placeholder: &'static str,
    _listed: Subscription,
}

impl EventEmitter<Picked> for QuickOpen {}

impl QuickOpen {
    pub fn new(
        project: &Entity<Project>,
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let listed = cx.observe(project, |this, project, cx| {
            let files = project.read(cx).files();
            if this.files != files {
                this.files = files;
                this.search();
                cx.notify();
            }
        });
        let mut this = Self {
            state: cx.new(|cx| CommandState::new(window, cx)),
            files: project.read(cx).files(),
            matches: Vec::new(),
            query: String::new(),
            placeholder,
            _listed: listed,
        };
        this.search();
        this
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Starts with `query`, as if it had been typed.
    pub fn ask_for(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        query.clone_into(&mut self.query);
        self.search();
        let query = query.to_owned();
        self.state
            .update(cx, |state, cx| state.set_query(query, window, cx));
    }

    fn search(&mut self) {
        let (name, _) = wanted(&self.query);
        if name.is_empty() && self.query.starts_with(':') {
            self.matches.clear();
            return;
        }
        let candidates: Vec<&std::path::Path> = self.files.iter().map(PathBuf::as_path).collect();
        self.matches = vortex_project::fuzzy_match(name, &candidates, MAX_RESULTS)
            .into_iter()
            .map(|m| m.index)
            .collect();
    }
}

impl QuickOpen {
    fn confirm(&self, row: usize, cx: &mut Context<Self>) {
        let (_, line) = wanted(&self.query);
        let file = self.matches.get(row).map(|&ix| self.files[ix].clone());
        if file.is_some() || line.is_some() {
            cx.emit(Picked { file, line });
        }
    }

    /// What `:13` alone does, in place of files.
    fn line_item(&self) -> Option<CommandItem> {
        if !self.query.starts_with(':') {
            return None;
        }
        let (_, line) = wanted(&self.query);
        let label = line.map_or_else(
            || "Type the number of a line".to_owned(),
            |line| format!("Go to line {}", line + 1),
        );
        Some(CommandItem::new().label(label))
    }
}

impl Render for QuickOpen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.matches.iter().map(|&ix| {
            let path = vortex_sys::slashed(&self.files[ix]);
            CommandItem::new()
                .label(SharedString::from(path.clone()))
                .child(move |_, cx| file_row(&path, cx))
        });
        let on_query = cx.entity().downgrade();
        let on_confirm = on_query.clone();
        let command = Command::new(&self.state)
            .filterable(false)
            .bordered(false)
            .placeholder(self.placeholder)
            .items(self.line_item())
            .items(items)
            .on_query(move |query, _, cx| {
                let _ = on_query.update(cx, |this, cx| {
                    query.clone_into(&mut this.query);
                    this.search();
                    cx.notify();
                });
            })
            .on_confirm(move |index, _, cx| {
                let _ = on_confirm.update(cx, |this, cx| this.confirm(index.row, cx));
            })
            .max_h(rems(28.));
        div().id("quick-open").test_support().child(command)
    }
}

/// An open session or a recent folder, which the palette goes to by name.
pub struct Destination {
    pub label: SharedString,
    pub action: Box<dyn Action>,
}

pub struct CommandPalette {
    state: Entity<CommandState>,
    destinations: Vec<Destination>,
}

impl CommandPalette {
    pub fn new(
        destinations: Vec<Destination>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            state: cx.new(|cx| CommandState::new(window, cx)),
            destinations,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }
}

impl Render for CommandPalette {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let items = COMMANDS.iter().map(|spec| {
            CommandItem::new()
                .label(spec.label)
                .keywords([spec.id])
                .action(spec.action())
                // Drawn here for the keys: the row's own hint has only the
                // first of two pressed one after the other.
                .child(move |_, cx| command_row(spec, cx))
        });
        let places = self.destinations.iter().map(|place| {
            CommandItem::new()
                .label(place.label.clone())
                .action(place.action.boxed_clone())
        });
        let command = Command::new(&self.state)
            .bordered(false)
            .highlight_matches(true)
            .placeholder("Type a command, or the name of a session or folder")
            .items(items)
            .items(places)
            .on_confirm(|_, window, cx| window.close_dialog(cx))
            .max_h(rems(28.));
        div().id("command-palette").test_support().child(command)
    }
}

/// The file's name first, which is what one looks for, then its folder.
fn file_row(path: &str, cx: &App) -> impl IntoElement + use<> {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    h_flex()
        .w_full()
        .min_w_0()
        .gap_2()
        .child(file_icon::file(name, cx))
        .child(
            div()
                .flex_none()
                .max_w_2_3()
                .truncate()
                .child(name.to_owned()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(folder.to_owned()),
        )
}

fn command_row(spec: &CommandSpec, cx: &App) -> impl IntoElement + use<> {
    let action = spec.action();
    let bindings = cx.key_bindings();
    let bindings = bindings.borrow();
    let keys = bindings.bindings_for_action(action.as_ref()).last();
    h_flex()
        .w_full()
        .gap_2()
        .child(div().flex_1().min_w_0().truncate().child(spec.label))
        .children(keys.map(|binding| {
            div()
                .flex_none()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(keys::worded(&keys::written(binding)))
        }))
}

/// Shows `view` in a borderless dialog sized for a picker.
pub fn open_in_dialog<V: Render>(view: Entity<V>, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, window, _| {
        let view = view.clone();
        dialog
            .close_button(false)
            .p_0()
            .w(window.rem_size() * DIALOG_WIDTH_REMS)
            .content(move |content, _, _| content.child(view.clone()))
    });
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn a_line_is_told_from_the_name_before_it() {
        assert_eq!(wanted("main.rs:13"), ("main.rs", Some(12)));
        assert_eq!(wanted("main.rs:"), ("main.rs", None));
        assert_eq!(wanted(":7"), ("", Some(6)));
        assert_eq!(wanted("a:b"), ("a:b", None));
        assert_eq!(wanted("main"), ("main", None));
    }
}
