//! Asks before a tab, a window or Vortex is closed with something that would
//! be lost: a session whose turn still runs stops there, with the messages
//! waiting for the turn, programs in its terminals end, and files edited
//! but not saved go back to what is
//! on disk.

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, ClickEvent, Context, Entity, ParentElement as _, Window,
    component::{
        TitleBar, WindowExt as _,
        button::{Button, ButtonVariant, ButtonVariants as _},
        dialog::{AlertDialog, DialogFooter},
    },
};

use super::{Destination, Workspace};
use crate::{chat_panel::ChatPanel, editor_pane::Document, updates::Updates, windows};

impl Workspace {
    pub(super) fn ask_to_close_chat(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ask_to_close_these(vec![panel.clone()], "Close this session?", window, cx);
    }

    /// The other tabs in the group of `panel`.
    pub(super) fn ask_to_close_others(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let others = self.tabs_beside(panel, cx);
        self.ask_to_close_these(others, "Close the other sessions?", window, cx);
    }

    /// Every tab of the project `panel` works in.
    pub(super) fn ask_to_close_project(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = panel.read(cx).project().clone();
        let panels = self.chats.iter().map(|tab| &tab.panel);
        let of_project = panels.filter(|panel| *panel.read(cx).project() == project);
        let title = "Close the project's sessions?";
        self.ask_to_close_these(of_project.cloned().collect(), title, window, cx);
    }

    /// Closes `panels`, asking once when any has something to lose.
    fn ask_to_close_these(
        &mut self,
        panels: Vec<Entity<ChatPanel>>,
        title: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closing = panels.iter().map(|panel| panel.read(cx));
        let asked = Asked {
            title,
            verb: "Close",
            agents: names_at_work(closing.clone(), cx),
            programs: closing.map(|panel| panel.programs(cx)).sum(),
            unsaved: Vec::new(),
        };
        if asked.loses_nothing() {
            for panel in &panels {
                self.close_chat(panel, window, cx);
            }
            return;
        }
        let workspace = cx.entity().downgrade();
        ask(asked, window, cx, move |window, cx| {
            for panel in &panels {
                let _ = workspace.update(cx, |this, cx| this.close_chat(panel, window, cx));
            }
        });
    }

    /// Moves the session of `panel`, whose terminals end with its tab here.
    pub(super) fn ask_to_move(
        &mut self,
        panel: &Entity<ChatPanel>,
        to: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = Asked {
            title: "Move this session?",
            verb: "Move",
            agents: Vec::new(),
            programs: panel.read(cx).programs(cx),
            unsaved: Vec::new(),
        };
        if asked.loses_nothing() {
            self.move_session(panel, to, window, cx);
            return;
        }
        let (workspace, moved) = (cx.entity().downgrade(), panel.clone());
        ask(asked, window, cx, move |window, cx| {
            let _ = workspace.update(cx, |this, cx| this.move_session(&moved, to, window, cx));
        });
    }

    /// The names of the sessions at work in this window, those that wait for
    /// the user said to.
    fn at_work(&self, cx: &App) -> Vec<String> {
        names_at_work(self.chats.iter().map(|tab| tab.panel.read(cx)), cx)
    }

    /// The programs this window's terminals run.
    fn programs(&self, cx: &App) -> usize {
        let chats = self.chats.iter().map(|tab| tab.panel.read(cx));
        chats.map(|chat| chat.programs(cx)).sum()
    }

    /// The files edited in this window and not saved.
    fn unsaved(&self, cx: &App) -> Vec<Entity<Document>> {
        let projects = self.projects.iter().map(|(project, _)| project.read(cx));
        projects
            .flat_map(|project| project.editors(cx))
            .flat_map(|editor| editor.read(cx).unsaved(cx))
            .collect()
    }
}

/// More sessions than this are counted, not named.
const MAX_NAMED: usize = 3;

/// "Fix the build is still working", for each of `panels` that is.
fn names_at_work<'a>(panels: impl Iterator<Item = &'a ChatPanel>, cx: &App) -> Vec<String> {
    let at_work = panels.filter(|panel| panel.is_working(cx));
    at_work
        .map(|panel| {
            let name = crate::chat_panel::tab_title(panel.chat().read(cx).title());
            if panel.is_waiting(cx) {
                format!("“{name}” is waiting for you")
            } else {
                format!("“{name}” is still working")
            }
        })
        .collect()
}

/// Quits Vortex, asking first when something would be lost.
pub(crate) fn quit(window: &mut Window, cx: &mut App) {
    end_all(("Quit Vortex?", "Quit"), window, cx, |_, cx| cx.quit());
}

/// Starts the installed update in place of this version, asking first as
/// [`quit`] does.
pub(super) fn restart(updates: Entity<Updates>, window: &mut Window, cx: &mut App) {
    end_all(("Restart Vortex?", "Restart"), window, cx, move |_, cx| {
        updates.update(cx, Updates::restart);
    });
}

/// Does `end`, which ends every window, once nothing would be lost.
fn end_all(
    words: (&'static str, &'static str),
    window: &mut Window,
    cx: &mut App,
    end: impl Fn(&mut Window, &mut App) + Clone + 'static,
) {
    let asked = Asked::about(None, words, cx);
    if asked.loses_nothing() {
        end(window, cx);
    } else {
        ask(asked, window, cx, end);
    }
}

/// The bar whose buttons, where the system draws none, close the window
/// without asking it first.
pub(super) fn title_bar() -> TitleBar {
    TitleBar::new().on_close_window(|_, window, cx| {
        if may_close(window, cx) {
            window.remove_window();
        }
    })
}

/// Whether `window` may close now; if not, the user is asked, and closing it
/// is up to the answer.
pub(super) fn may_close(window: &mut Window, cx: &mut App) -> bool {
    let this = Some(window.window_handle());
    let asked = Asked::about(this, ("Close this window?", "Close"), cx);
    let may = asked.loses_nothing();
    if !may {
        ask(asked, window, cx, |window, _| window.remove_window());
    }
    may
}

/// What would be lost by `verb`.
#[derive(Clone)]
struct Asked {
    title: &'static str,
    verb: &'static str,
    /// The sessions at work, by name.
    agents: Vec<String>,
    /// The programs running in terminals.
    programs: usize,
    unsaved: Vec<Entity<Document>>,
}

impl Asked {
    /// What closing `window`, or every one, would lose.
    fn about(
        window: Option<AnyWindowHandle>,
        (title, verb): (&'static str, &'static str),
        cx: &App,
    ) -> Self {
        let unsaved = windows::workspaces(window, cx)
            .flat_map(|workspace| workspace.read(cx).unsaved(cx))
            .collect();
        Self {
            title,
            verb,
            agents: windows::workspaces(window, cx)
                .flat_map(|workspace| workspace.read(cx).at_work(cx))
                .collect(),
            programs: windows::workspaces(window, cx)
                .map(|workspace| workspace.read(cx).programs(cx))
                .sum(),
            unsaved,
        }
    }

    fn loses_nothing(&self) -> bool {
        self.agents.is_empty() && self.programs == 0 && self.unsaved.is_empty()
    }

    fn description(&self, cx: &App) -> String {
        let agents = match self.agents.as_slice() {
            [] => String::new(),
            [one] => {
                format!("{one}. This stops its agent, and messages waiting to be sent are lost.")
            }
            [some @ .., last] if some.len() < MAX_NAMED => format!(
                "{} and {last}. This stops their agents, and messages waiting to be sent are lost.",
                some.join(", ")
            ),
            many => format!(
                "{} agents are still working. This stops them, and messages waiting to be sent \
                 are lost.",
                many.len()
            ),
        };
        let files = match self.unsaved.as_slice() {
            [] => String::new(),
            [one] => format!("{} has changes that are not saved.", one.read(cx).title()),
            more => format!("{} files have changes that are not saved.", more.len()),
        };
        let programs = match self.programs {
            0 => String::new(),
            1 => "A program is still running in a terminal and ends too.".to_owned(),
            count => format!("{count} programs are still running in terminals and end too."),
        };
        let said = [files, agents, programs];
        let said: Vec<String> = said.into_iter().filter(|part| !part.is_empty()).collect();
        said.join(" ")
    }
}

/// Asks `asked`, in place of what else is asked in `window`, and does `end`
/// once agreed to and, if the user wants them kept, every file is saved.
fn ask(
    asked: Asked,
    window: &mut Window,
    cx: &mut App,
    end: impl Fn(&mut Window, &mut App) + Clone + 'static,
) {
    let description = asked.description(cx);
    window.close_all_dialogs(cx);
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let dialog = dialog.title(asked.title).description(description.clone());
        if asked.unsaved.is_empty() {
            confirm(dialog, asked.verb, end.clone())
        } else {
            dialog.footer(save_first(&asked, end.clone()))
        }
    });
}

fn confirm(
    dialog: AlertDialog,
    verb: &'static str,
    end: impl Fn(&mut Window, &mut App) + 'static,
) -> AlertDialog {
    dialog
        .confirm()
        .ok_text(verb)
        .ok_variant(ButtonVariant::Danger)
        .on_ok(move |_, window, cx| {
            end(window, cx);
            true
        })
}

fn save_first(
    asked: &Asked,
    end: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> DialogFooter {
    let (unsaved, drop_them) = (asked.unsaved.clone(), end.clone());
    let discard = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        window.close_dialog(cx);
        drop_them(window, cx);
    };
    let save = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        window.close_dialog(cx);
        save_then(&unsaved, end.clone(), window, cx);
    };
    let cancel = Button::new("cancel-close").label("Cancel");
    DialogFooter::new()
        .child(
            Button::new("discard-changes")
                .label(format!("{} Without Saving", asked.verb))
                .on_click(discard),
        )
        .child(cancel.on_click(|_, window, cx| window.close_dialog(cx)))
        .child(
            Button::new("save-changes")
                .primary()
                .label(format!("Save and {}", asked.verb))
                .on_click(save),
        )
}

/// Saves `documents`, then does `end` unless one could not be saved.
fn save_then(
    documents: &[Entity<Document>],
    end: impl FnOnce(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let saves: Vec<_> = documents
        .iter()
        .map(|document| document.update(cx, |document, cx| document.save(window, cx)))
        .collect();
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        for save in saves {
            if !save.await {
                return;
            }
        }
        let _ = cx.update_window(handle, |_, window, cx| end(window, cx));
    })
    .detach();
}
