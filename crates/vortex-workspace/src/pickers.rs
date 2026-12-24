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
    keys,
    project::Project,
};

const MAX_RESULTS: usize = 200;
const DIALOG_WIDTH_REMS: f32 = 40.0;

pub enum QuickOpenEvent {
    Open(PathBuf),
}

pub struct QuickOpen {
    state: Entity<CommandState>,
    files: Arc<[PathBuf]>,
    matches: Vec<usize>,
    query: String,
    _listed: Subscription,
}

impl EventEmitter<QuickOpenEvent> for QuickOpen {}

impl QuickOpen {
    pub fn new(project: &Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
            _listed: listed,
        };
        this.search();
        this
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    fn search(&mut self) {
        let candidates: Vec<&std::path::Path> = self.files.iter().map(PathBuf::as_path).collect();
        self.matches = vortex_project::fuzzy_match(&self.query, &candidates, MAX_RESULTS)
            .into_iter()
            .map(|m| m.index)
            .collect();
    }
}

impl QuickOpen {
    fn confirm(&self, row: usize, cx: &mut Context<Self>) {
        if let Some(&ix) = self.matches.get(row) {
            cx.emit(QuickOpenEvent::Open(self.files[ix].clone()));
        }
    }
}

impl Render for QuickOpen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.matches.iter().map(|&ix| {
            CommandItem::new().label(SharedString::from(
                self.files[ix].to_string_lossy().into_owned(),
            ))
        });
        let on_query = cx.entity().downgrade();
        let on_confirm = on_query.clone();
        let command = Command::new(&self.state)
            .filterable(false)
            .bordered(false)
            .placeholder("Search files by name")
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
